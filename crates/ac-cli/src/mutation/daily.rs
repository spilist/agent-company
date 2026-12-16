use super::{Result, output};
use crate::docs::{mutation_succeeded, publish_mutation};
use std::{env, fs, path::Path, process::Command};

const NOTES: &str = "vendor/overlord/AC-INTEGRATION.md";

fn exchange(tree: &Path) -> Option<(&'static str, String)> {
    let notes = fs::read_to_string(tree.join(NOTES)).ok()?;
    let reviewed = notes
        .lines()
        .find_map(|line| line.strip_prefix("Reviewed upstream `")?.strip_suffix("`."))?;
    let valid = |s: &str| s.len() == 40 && s.bytes().all(|b| b.is_ascii_hexdigit());
    if !valid(reviewed) {
        return None;
    }
    let base = super::review::git(
        tree,
        &[
            "log",
            "-1",
            "--format=%H",
            &format!("-S{reviewed}"),
            "--",
            NOTES,
        ],
    )
    .ok()?;
    let base = base.trim();
    if !valid(base) {
        return None;
    }
    let changed = super::review::git(
        tree,
        &["diff", "--name-only", base, "HEAD", "--", "vendor/overlord"],
    )
    .ok()?;
    let local = changed.lines().count();
    let remote = output(
        Command::new("timeout")
            .current_dir(tree)
            .env("GIT_TERMINAL_PROMPT", "0")
            .args([
                "-k",
                "2",
                "15",
                "git",
                "ls-remote",
                "--exit-code",
                "https://github.com/corca-ai/overlord.git",
                "refs/heads/main",
            ]),
    )
    .ok();
    let head = remote
        .as_deref()
        .and_then(|b| std::str::from_utf8(b).ok())
        .and_then(|s| s.trim_end().strip_suffix("\trefs/heads/main"))
        .filter(|s| valid(s));
    let level = match head {
        None => "unknown",
        Some(h) if h != reviewed || local > 0 => "attention",
        _ => "ok",
    };
    Some((
        level,
        format!(
            "corca-ai/overlord {reviewed} → {} · AC {base} 이후 변경 파일 {local}개",
            head.unwrap_or("조회 실패")
        ),
    ))
}

fn suite(tree: &Path, out: &Path, publish: bool, ac: &Path) -> Result<(bool, bool, bool)> {
    if !Command::new("cargo")
        .args(["xtask", "formal"])
        .current_dir(tree)
        .status()?
        .success()
    {
        return Err("cargo xtask formal failed".into());
    }
    let run = tempfile::tempdir_in(out)?;
    let request = run.path().join("mutation-observe.json");
    let status = Command::new("cargo")
        .current_dir(tree)
        .args([
            "run",
            "--locked",
            "--quiet",
            "--bin",
            "ac",
            "--",
            "mutation",
            "run",
            "--check-clean",
            "--report",
        ])
        .arg(out.join("mutation-report.json"))
        .arg("--observe")
        .arg(&request)
        .status()?;
    let fresh = request.is_file();
    let current = out.join("mutation-observe.json");
    if fresh {
        if publish {
            let mut batch: serde_json::Value = serde_json::from_slice(&fs::read(&request)?)?;
            if let Some(rows) = batch["command"]["readings"]
                .as_array_mut()
                .filter(|rows| rows.len() < 50)
            {
                let (level, summary) = exchange(tree).unwrap_or_else(|| {
                    ("unknown", "Overlord 비교 기준을 확인할 수 없습니다".into())
                });
                rows.push(serde_json::json!({"subject":"Overlord exchange","level":level,"summary":summary}));
                super::atomic(&request, &serde_json::to_vec_pretty(&batch)?)?;
            }
        }
        fs::rename(request, &current)?;
    }
    let applied = if publish_mutation(publish, fresh) {
        Command::new(ac)
            .args(["workspace", "apply"])
            .arg(env::var("AC_WORKSPACE_ENDPOINT")?)
            .arg(env::var_os("AC_SESSION_CREDENTIAL").ok_or("missing session credential")?)
            .arg(current)
            .status()?
            .success()
    } else {
        true
    };
    Ok((status.success(), fresh, applied))
}

pub(super) fn run(args: &[String]) -> Result<bool> {
    let (out, flags) = args.split_first().ok_or(super::USAGE)?;
    let out = std::path::absolute(out)?;
    fs::create_dir_all(&out)?;
    let runtime = env::var_os("XDG_RUNTIME_DIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| format!("/run/user/{}", rustix::process::getuid().as_raw()).into());
    let lock = fs::File::create(runtime.join("agent-company-mutation.lock"))?;
    lock.try_lock()?;
    let mut ac = env::current_exe()?;
    let mut publish = false;
    let mut flags = flags.iter();
    while let Some(flag) = flags.next() {
        match flag.as_str() {
            "--ac" => ac = flags.next().ok_or(super::USAGE)?.into(),
            "--publish" => publish = true,
            _ => return Err(super::USAGE.into()),
        }
    }
    if publish {
        env::var("AC_WORKSPACE_ENDPOINT")?;
        env::var("AC_SESSION_CREDENTIAL")?;
    }
    let revision = if publish { "refs/heads/main" } else { "HEAD" };
    let slot: serde_json::Value = serde_json::from_slice(&output(Command::new(&ac).args([
        "slot",
        "claim",
        ".",
        "daily-mutation",
        "--ref",
        revision,
    ]))?)?;
    let token = slot["token"].as_str().ok_or("missing slot token")?;
    let result = slot["tree"]
        .as_str()
        .ok_or_else(|| "missing slot path".into())
        .and_then(|tree| suite(Path::new(tree), &out, publish, &ac));
    let released = Command::new(ac)
        .args(["slot", "release", token, "--discard"])
        .status()?
        .success();
    if !released {
        eprintln!("daily-mutation slot release failed")
    }
    let (runner_ok, fresh, applied) = result?;
    Ok(mutation_succeeded(runner_ok, fresh, applied, released))
}
