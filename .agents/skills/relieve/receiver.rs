//! Foreground operator aid only. Never sends a message, starts a turn or rebinds main.
use super::Result;
use serde_json::{Value, json};
use std::{env, fs, io::IsTerminal, path::Path, process::Command, time::Duration};

fn rows<'a>(v: &'a Value, field: &str) -> Result<&'a [Value]> {
    v[field]
        .as_array()
        .map(Vec::as_slice)
        .ok_or_else(|| format!("Missing {field}").into())
}

fn inspect(view: &Value, me: &str, provider: &str) -> Result<Value> {
    let mut registrations = rows(view, "sessions")?
        .iter()
        .filter(|v| v["provider_session"] == provider);
    let session = registrations.next().ok_or("No matching registration")?;
    let mut active = rows(view, "commissions")?
        .iter()
        .filter(|v| v["revoked_at"].is_null());
    let commission = active.next().ok_or("Main is vacant")?;
    if session["engine"] != "codex"
        || session["id"] != me
        || registrations.next().is_some()
        || view["actor"] != me
        || view["main_brief"]["main_session"] != me
        || commission["role"] != "main"
        || commission["session"] != me
        || active.next().is_some()
        || rows(view, "threads")?
            .iter()
            .any(|t| t["route_role"] == "main" && t["session"] != me)
    {
        return Err(
            "Check the single registered, authenticated and routed main before recovery".into(),
        );
    }
    let delivery = &view["delivery"];
    let receiver = rows(delivery, "receivers")?
        .iter()
        .find(|v| v["session"] == me);
    let mut pending = 0u64;
    for v in rows(delivery, "pending")?
        .iter()
        .filter(|v| v["session"] == me)
    {
        pending = pending
            .checked_add(v["count"].as_u64().ok_or("Missing pending count")?)
            .ok_or("Invalid count")?;
    }
    let unseen = rows(delivery, "attempts")?
        .iter()
        .filter(|a| a["session"] == me && a["hook"] != true && a["seen_at"].is_null())
        .count();
    Ok(json!({
        "commission":commission["id"].as_str().ok_or("Missing commission")?,
        "generation":commission["generation"].as_u64().ok_or("Missing generation")?,
        "receiver": receiver.and_then(|v|v["receiver"].as_str()).unwrap_or("unknown"),
        "pending":pending, "unseen":unseen, "owed":rows(view,"owed_replies")?.len(),
    }))
}

// Closing the old pane changes the delivery label before the next survey.
// The live pane checks guard identity. Keep all handoff and delivery checks.
fn same_handoff(mut first: Value, mut next: Value) -> bool {
    first["receiver"].take();
    next["receiver"].take();
    first == next
}

fn stopped(panes: &[Value], provider: &str, shell: &str) -> Result {
    if panes.iter().any(|p| {
        !p["agent"].is_string()
            || !p["pane"].is_string()
            || p["session_id"] == provider
            || p["agent"] == "codex"
                && (p["state_approx"] != false
                    || p["session_id"].as_str().is_none_or(str::is_empty))
    }) {
        return Err("Codex still present or unidentified. Leave live sessions intact".into());
    }
    if !panes
        .iter()
        .any(|p| p["pane"] == shell && p["agent"] == "shell")
    {
        return Err("Run from a shell pane visible to the configured local Overlord".into());
    }
    Ok(())
}

fn survey(base: &str) -> Result<Value> {
    let bytes = ureq::Agent::config_builder()
        .max_redirects(0)
        .timeout_global(Some(Duration::from_secs(3)))
        .build()
        .new_agent()
        .get(format!("{base}/api/sessions?watcher=1"))
        .header("x-overlord", "ac")
        .call()?
        .body_mut()
        .with_config()
        .limit(16 * 1024 * 1024)
        .read_to_vec()?;
    Ok(serde_json::from_slice(&bytes)?)
}

fn guard(store: &Path) -> Result<fs::File> {
    let file = fs::File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(store.join("main-receiver.lock"))?;
    file.try_lock()
        .map_err(|_| "Another operator already holds the receiver lock")?;
    Ok(file)
}

// Closing the frontend need not release the server's thread writer.
// Probe only. Codex owns the lock and decides whether it can actually resume.
fn writer_busy(home: &Path, provider: &str) -> Result<bool> {
    let path = home
        .join("thread-writer-locks")
        .join(format!("{provider}.lock"));
    let file = match fs::File::open(path) {
        Ok(file) => file,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(e.into()),
    };
    match file.try_lock_shared() {
        Ok(()) => Ok(false),
        Err(fs::TryLockError::WouldBlock) => Ok(true),
        Err(fs::TryLockError::Error(e)) => Err(e.into()),
    }
}

// The shared server may keep the writer briefly after the last client leaves.
// Reconnecting to it cannot give the pane ownership of the rollout.
fn wait_for_writer(home: &Path, provider: &str, limit: Duration) -> Result {
    let start = std::time::Instant::now();
    let mut next_notice = 10;
    while writer_busy(home, provider)? {
        if start.elapsed() >= limit {
            return Err("The Codex writer is still active. Leave the server and lock intact; retry after the other client releases the thread.".into());
        }
        let elapsed = start.elapsed().as_secs();
        if elapsed >= next_notice {
            eprintln!(
                "Codex is still releasing the thread ({elapsed}/{}s).",
                limit.as_secs()
            );
            next_notice += 10;
        }
        std::thread::sleep(Duration::from_secs(1));
    }
    Ok(())
}

fn launch(provider: &str) -> Command {
    let mut cmd = Command::new("codex");
    cmd.args([
        "--no-daemon",
        "-c",
        r#"tui.terminal_title=["spinner","run-state","thread-id"]"#,
        "resume",
        provider,
    ]);
    cmd
}

pub fn operator(args: &[&str]) -> Result {
    let &[
        mode @ ("check" | "resume"),
        root,
        endpoint,
        overlord,
        me,
        provider,
    ] = args
    else {
        return Err(
            "cargo xtask main-receiver check|resume STORE ENDPOINT OVERLORD ME PROVIDER_SESSION"
                .into(),
        );
    };
    if me.is_empty()
        || me.len() > 128
        || !me
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
        || provider.len() != 36
        || !provider.bytes().enumerate().all(|(i, b)| {
            if matches!(i, 8 | 13 | 18 | 23) {
                b == b'-'
            } else {
                b.is_ascii_hexdigit()
            }
        })
    {
        return Err("Supply a registered main ID and exact Codex thread UUID".into());
    }
    let store = Path::new(root);
    let read = || -> Result<Value> {
        // Comments and wiki are what the whole snapshot outgrows first and this check reads
        // neither; an installed `ac` that predates `--omit` refuses it, so ask again for the whole.
        let show = |omit: &[&str]| {
            Command::new(store.join("runtime/current/ac"))
                .args(["workspace", "show", endpoint])
                .arg(store.join("credentials").join(format!("{me}.key")))
                .args(omit)
                .output()
        };
        let mut output = show(&["--omit", "comments,wiki"])?;
        if !output.status.success() {
            output = show(&[])?;
        }
        if !output.status.success() {
            return Err("Authenticated workspace show failed".into());
        }
        inspect(&serde_json::from_slice(&output.stdout)?, me, provider)
    };
    let home = env::var_os("CODEX_HOME")
        .filter(|v| !v.is_empty())
        .map(std::path::PathBuf::from)
        .or_else(|| std::env::home_dir().map(|h| h.join(".codex")))
        .ok_or("Cannot locate Codex home")?;
    let first = read()?;
    println!("{first}");
    let snapshot = survey(overlord)?;
    let panes = rows(&snapshot, "sessions")?;
    if mode == "check" {
        let matches: Vec<_> = panes
            .iter()
            .filter(|p| p["session_id"] == provider)
            .map(|p| {
                json!({
                    "pane":p["pane"], "agent":p["agent"], "state":p["state"],
                    "approximate":p["state_approx"], "questions":p["pending_questions"]
                })
            })
            .collect();
        println!(
            "{}",
            json!({"matching_panes":matches,"writer_busy":writer_busy(&home, provider)?})
        );
        return Ok(());
    }
    if !std::io::stdin().is_terminal() || !std::io::stdout().is_terminal() {
        return Err("Resume needs a foreground terminal".into());
    }
    let _lock = guard(store)?;
    let shell = env::var("TMUX_PANE")?;
    stopped(panes, provider, &shell)?;
    if first["unseen"] != 0 || first["owed"] != 0 {
        return Err("Resolve outstanding replies and uncertain typed deliveries first".into());
    }
    if writer_busy(&home, provider)? {
        eprintln!(
            "Waiting for the thread writer (typically 60s, limit 90s). Codex will reopen automatically."
        );
        wait_for_writer(&home, provider, Duration::from_secs(90))?;
    }
    // Cross the daemon's 800 ms scan cache and re-read the commission under the lock.
    std::thread::sleep(Duration::from_secs(1));
    if !same_handoff(first, read()?) {
        return Err("Main or delivery changed. Inspect again".into());
    }
    stopped(rows(&survey(overlord)?, "sessions")?, provider, &shell)?;
    wait_for_writer(&home, provider, Duration::ZERO)?;
    eprintln!("Writer free. Reopening the same Codex thread.");
    super::run(&mut launch(provider))
}

#[path = "receiver_tests.rs"]
mod tests;
pub use tests::cases;
