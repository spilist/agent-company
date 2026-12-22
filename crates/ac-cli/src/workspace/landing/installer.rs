//! Standalone installation job. The caller must run it in a separate supervised unit, not as a
//! child of the workspace service that `./install.sh` stops. This module does not enqueue units.
use super::Result;
use std::{path::Path, process::Command};

/// A reused install slot can still have the last worker's links. Only detach
/// those links. The installer builds its own tools and stages the web separately.
pub(super) fn private_tools(tree: &Path) -> Result<()> {
    let root = tree.join(".tools");
    if root.is_symlink() {
        std::fs::remove_file(root)?;
    } else {
        for path in [root.join("bin"), root.join("lib")] {
            if path.is_symlink() {
                std::fs::remove_file(path)?;
            }
        }
    }
    Ok(())
}

/// Refuse a moved or dirty checkout immediately before executing the upgrade.
pub fn job(checkout: &Path, commit: &str) -> Result<()> {
    if !super::oid(commit) {
        return Err("Installer needs a full lowercase commit ID".into());
    }
    let checkout = checkout.canonicalize()?;
    let git = |args: &[&str]| -> Result<String> {
        let result = Command::new("git")
            .current_dir(&checkout)
            .args(args)
            .output()?;
        if !result.status.success() {
            return Err("Cannot verify installer checkout".into());
        }
        Ok(String::from_utf8(result.stdout)?.trim().into())
    };
    if Path::new(&git(&["rev-parse", "--show-toplevel"])?) != checkout {
        return Err("Installer path is not a checkout root".into());
    }
    if git(&["rev-parse", "HEAD"])? != commit {
        return Err("Installer checkout is not the merged revision".into());
    }
    if !git(&["status", "--porcelain", "--untracked-files=normal"])?.is_empty() {
        return Err("Installer checkout has uncommitted files".into());
    }
    if !Command::new(checkout.join("install.sh"))
        .current_dir(checkout)
        .env("AC_UPGRADE_REVISION", commit)
        .status()?
        .success()
    {
        return Err(
            "./install.sh failed; inspect the install and its backup before retrying".into(),
        );
    }
    Ok(())
}

/// Recheck the durable report fence at the actual job boundary. Database triggers keep the
/// task and its mission unchanged until the supervisor confirms installation.
pub fn fenced_job(store: &Path, checkout: &Path, commit: &str) -> Result<()> {
    let db = crate::storage::read_database(&store.join("journal.sqlite3"))?;
    let task: Option<String> = rusqlite::OptionalExtension::optional(db.query_row("SELECT f.task FROM landing_install_fence f JOIN landing_progress p ON p.task=f.task AND p.report=f.report AND p.status='active' JOIN tasks t ON t.id=f.task WHERE f.merged_commit=?1 AND json_extract(t.document,'$.state.phase')='reported' AND json_extract(t.document,'$.latest_report')=f.report", [commit], |row| row.get(0)))?;
    let task = task.ok_or("Installer has no current fenced report")?;
    let main =
        super::super::lifecycle::main_session(&db)?.ok_or("Installer has no current main")?;
    if super::super::authority::find(
        &db,
        &main,
        Some(&format!("task:{task}")),
        super::super::generated::Capability::Manage,
    )?
    .is_none()
    {
        return Err("Installer main lacks current authority".into());
    }
    job(checkout, commit)
}

/// Reserve once before invoking systemd-run. A lost response or manager restart is uncertain and
/// is never retried automatically. The service name deliberately avoids agent-company-*.
pub fn launch(
    store: &Path,
    report: &str,
    checkout: &Path,
    commit: &str,
    ac: &Path,
    systemd_run: &Path,
) -> Result<String> {
    launch_reviewed(store, report, checkout, commit, ac, systemd_run, None)
}

pub(super) fn launch_reviewed(
    store: &Path,
    report: &str,
    checkout: &Path,
    commit: &str,
    ac: &Path,
    systemd_run: &Path,
    review: Option<&serde_json::Value>,
) -> Result<String> {
    use std::{fs::OpenOptions, io::Write};
    crate::journal::store::validate_key(report)?;
    if !super::oid(commit) {
        return Err("Installer needs a full lowercase commit ID".into());
    }
    let digest = crate::storage::digest(report.as_bytes());
    let unit = format!("ac-landing-{}", &digest[..32]);
    let checkout = checkout.canonicalize()?;
    let path = std::env::var("PATH").map_err(|_| "Installer requires a UTF-8 PATH")?;
    let settings = match std::env::var_os("AC_SETTINGS") {
        Some(path) => std::path::PathBuf::from(path),
        None => std::path::PathBuf::from(
            std::env::var_os("HOME").ok_or("Installer requires HOME or AC_SETTINGS")?,
        )
        .join(".config/agent-company/workspace.env"),
    };
    let settings = settings
        .to_str()
        .ok_or("Installer settings path is not UTF-8")?;
    let mut reservation = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(store.join("landing-install.json"))?;
    let mut record = serde_json::json!({"report":report,"commit":commit,"checkout":checkout,"unit":unit,"settings":settings,"path":path});
    if let Some(receipt) = review {
        record["review"] = receipt.clone();
    }
    reservation.write_all(serde_json::to_string(&record)?.as_bytes())?;
    reservation.sync_all()?;
    std::fs::File::open(store)?.sync_all()?;
    let mut command = Command::new(systemd_run);
    command
        .args(["--user", "--property=RemainAfterExit=yes"])
        .arg(format!("--unit={unit}"))
        .arg(format!(
            "--setenv=AC_STORE={}",
            store.canonicalize()?.display()
        ))
        .arg(format!("--setenv=AC_SETTINGS={settings}"))
        .arg(format!("--setenv=PATH={path}"))
        .arg(ac)
        .args(["workspace", "landing-install-job"])
        .arg(store)
        .arg(&checkout)
        .arg(commit);
    super::bounded(command, b"").map_err(
        |_| "Installer launch outcome is unknown; inspect its reservation and unit before retrying",
    )?;

    Ok(unit)
}

pub const RETRIES: usize = 2;

fn reservation(store: &Path) -> Result<(serde_json::Value, String, String)> {
    let reservation: serde_json::Value =
        serde_json::from_slice(&std::fs::read(store.join("landing-install.json"))?)?;
    let unit = reservation["unit"]
        .as_str()
        .ok_or("Invalid installer reservation")?
        .to_owned();
    let commit = reservation["commit"]
        .as_str()
        .filter(|s| super::oid(s))
        .ok_or("Invalid installer reservation")?
        .to_owned();
    if !unit.starts_with("ac-landing-") || !unit[11..].bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("Invalid installer unit".into());
    }
    Ok((reservation, unit, commit))
}

/// A missing or reset unit is unknown, never evidence that a launch did not run.
pub fn status(store: &Path, systemctl: &Path) -> Result<serde_json::Value> {
    let (_, unit, commit) = reservation(store)?;
    let mut command = Command::new(systemctl);
    command.args([
        "--user",
        "show",
        "--property=LoadState",
        "--property=ActiveState",
        "--property=SubState",
        "--property=Result",
        "--property=ExecMainStatus",
        "--property=InvocationID",
        &unit,
    ]);
    let Ok(bytes) = super::bounded(command, b"") else {
        return Ok(serde_json::json!({"status":"unknown", "unit":unit}));
    };
    let text = String::from_utf8(bytes)?;
    let field = |name: &str| text.lines().find_map(|line| line.strip_prefix(name));
    let active = field("ActiveState=");
    let installed = std::fs::read_to_string(store.join("runtime/current/revision"))
        .ok()
        .is_some_and(|value| value.trim() == commit);
    let busy = matches!(active, Some("activating" | "deactivating" | "reloading"))
        || (active == Some("active") && field("SubState=") != Some("exited"));
    let confirmed = installed
        && !store
            .join("runtime/upgrade-pending")
            .try_exists()
            .unwrap_or(true);
    let failed = field("LoadState=") == Some("loaded") && active == Some("failed");
    let status = if busy {
        "running"
    } else if confirmed {
        "installed"
    } else if failed {
        "failed"
    } else {
        "unknown"
    };
    let mut state = serde_json::json!({"status":status, "unit":unit, "commit":commit});
    if failed && status == "failed" {
        state["result"] = field("Result=").unwrap_or("").into();
        if let Some(code) = field("ExecMainStatus=")
            .and_then(|code| code.parse::<u8>().ok())
            .filter(|code| *code != 0)
        {
            state["exit"] = code.into();
        }
        if let Some(id) = field("InvocationID=").filter(valid_id) {
            state["invocation"] = id.into();
        }
    }
    Ok(state)
}

fn summary(line: &str) -> Option<String> {
    let (step, rest) = line.split_once('\t')?;
    let (code, kind) = rest.split_once('\t').unwrap_or((rest, ""));
    match step {
        "resolve npm"
        | "git archive"
        | "tar -xf"
        | "cargo xtask bootstrap-tools"
        | "cargo xtask context-hook-build"
        | "npm ci --ignore-scripts"
        | "formal verification"
        | "cargo build"
        | "npm run workspace"
        | "workspace upgrade"
        | "upgrade checks"
        | "clear upgrade stage"
        | "upgrade install"
        | "upgrade cleanup" => (),
        _ => return None,
    }
    let kind = match kind {
        "missing" => ", a file or directory was missing",
        "denied" => ", permission was denied",
        "space" => ", the disk was full",
        "memory" => ", memory ran out",
        "network" => ", the network failed",
        _ => "",
    };
    if code == "unknown" {
        return Some(format!("{step} (exit status unavailable{kind})"));
    }
    Some(format!(
        "{step} (exit status {}{kind})",
        code.parse::<u8>().ok()?
    ))
}

fn cause(store: &Path, invocation: &str, exit: Option<u8>) -> String {
    use std::io::Read;
    let path = store
        .join("runtime")
        .join(format!("landing-install-summary-{invocation}"));
    let mut text = String::new();
    let mut steps = Vec::new();
    if std::fs::File::open(path)
        .and_then(|file| file.take(512).read_to_string(&mut text))
        .is_ok()
    {
        steps.extend(
            text.split_inclusive('\n')
                .filter_map(|line| summary(line.strip_suffix('\n')?))
                .take(2),
        );
    }
    let detail = match exit {
        _ if !steps.is_empty() => steps.join(", "),
        Some(code) => format!("step unavailable (the unit exited with status {code})"),
        None => "step and exit status unavailable".into(),
    };
    format!("{detail}. Read journalctl --user _SYSTEMD_INVOCATION_ID={invocation}")
}

fn valid_id(id: &&str) -> bool {
    id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit())
}

fn exit_code(value: &serde_json::Value) -> Option<u8> {
    value["exit"].as_u64()?.try_into().ok()
}

const REQUESTS: u64 = 3;

pub fn supervise(store: &Path, systemctl: &Path) -> Result<serde_json::Value> {
    let mut state = status(store, systemctl)?;
    if state["status"] != "failed" {
        return Ok(state);
    }
    let (mut record, unit, _) = reservation(store)?;
    let invocation = state["invocation"].as_str().map(str::to_owned);
    let mut rows = record["retries"].as_array().cloned().unwrap_or_default();
    state["retries"] = rows.len().into();
    let Some(invocation) = invocation else {
        state["cause"] = format!("cause unavailable; read journalctl --user -u {unit}").into();
        state["status"] = "held".into();
        return Ok(state);
    };
    state["cause"] = cause(store, &invocation, exit_code(&state)).into();
    let index = match rows.iter().position(|row| row["invocation"] == invocation) {
        Some(index) => index,
        None if rows.len() >= RETRIES => {
            state["status"] = "held".into();
            return Ok(state);
        }
        None => {
            rows.push(
                serde_json::json!({"invocation":invocation, "requests":0, "exit":state["exit"]}),
            );
            rows.len() - 1
        }
    };
    state["retries"] = rows.len().into();
    let requests = rows[index]["requests"].as_u64().unwrap_or(0);
    if requests >= REQUESTS {
        state["status"] = "held".into();
        state["stalled"] = true.into();
        return Ok(state);
    }
    rows[index]["requests"] = (requests + 1).into();
    record["retries"] = rows.into();
    let mut file = tempfile::NamedTempFile::new_in(store)?;
    std::io::Write::write_all(&mut file, serde_json::to_string(&record)?.as_bytes())?;
    file.as_file().sync_all()?;
    file.persist(store.join("landing-install.json"))
        .map_err(|e| e.error)?;
    std::fs::File::open(store)?.sync_all()?;
    let mut command = Command::new(systemctl);
    command.args(["--user", "--no-block", "start", &unit]);
    if super::bounded(command, b"").is_err() {
        state["request"] = "unknown".into();
    }
    state["status"] = "retrying".into();
    Ok(state)
}

pub(super) fn notices(
    store: &Path,
    work: &super::Work,
    sha: &str,
    status: &serde_json::Value,
) -> Result<serde_json::Value> {
    let key = |kind: &str| {
        let digest = crate::storage::digest(format!("{kind}:{}:{sha}", work.report).as_bytes());
        format!("install-{kind}-{}", &digest[..32])
    };
    let unit = status["unit"].as_str().unwrap_or("the installer unit");
    let (record, _, _) = reservation(store)?;
    let mut notices = Vec::new();
    if let Some(invocation) = record["retries"][0]["invocation"].as_str().filter(valid_id) {
        let cause = cause(store, invocation, exit_code(&record["retries"][0]));
        notices.push(serde_json::json!({"key":key("failed"),"text":format!(
            "Automatic install of {sha} for report {} failed (unit {unit}, run {invocation}): {cause}. The queue reruns the same merge for up to {RETRIES} failed runs and posts again only if it stays held. Do not start a manual install while a rerun runs.",
            work.report)}));
    }
    if status["status"] == "held" {
        notices.push(serde_json::json!({"key":key("held"),"text":format!(
            "Automatic install of {sha} for report {} is held ({}, unit {unit}): {}. Run AC_UPGRADE_REVISION={sha} ./install.sh in the reserved checkout at {sha}, as the install step of docs/Landing.md (Install the held merge), without its cleanup. Once runtime/current/revision is {sha} and runtime/upgrade-pending is gone, the queue confirms the install, removes its own holds and moves to the next report.",
            work.report, held_reason(status), status["cause"].as_str().unwrap_or(""))}));
    }
    Ok(notices.into())
}

pub(super) fn waiting(
    report: &str,
    sha: &str,
    status: &serde_json::Value,
    notices: serde_json::Value,
) -> serde_json::Value {
    let held = format!("Queue report {report} held. {}", reason(status, sha));
    serde_json::json!({"hold_reason":held, "install_notices":notices})
}

fn reason(status: &serde_json::Value, sha: &str) -> String {
    let unit = status["unit"].as_str().unwrap_or("the installer unit");
    let cause = status["cause"].as_str().unwrap_or("");
    match status["status"].as_str() {
        Some("retrying") if status["request"] == "unknown" => format!(
            "Installer {unit} failed: {cause}. Rerun {}/{RETRIES} of the same merge requested; the request outcome is unknown and is observed again",
            status["retries"]
        ),
        Some("retrying") => format!(
            "Installer {unit} failed: {cause}. Rerun {}/{RETRIES} of the same merge requested",
            status["retries"]
        ),
        Some("held") => format!(
            "Installer {unit} {}: {cause}. Install {sha} per docs/Landing.md (Install the held merge); the queue confirms it from runtime/current/revision",
            held_reason(status)
        ),
        _ => format!("Waiting for installer {status}"),
    }
}

pub(super) fn held_reason(status: &serde_json::Value) -> String {
    if status["stalled"] == true {
        format!("{REQUESTS} rerun requests did not start the unit")
    } else if status["invocation"].is_null() {
        "systemd named no run to rerun".into()
    } else {
        format!("failed after {} reruns", status["retries"])
    }
}

#[cfg(test)]
#[path = "installer_tests.rs"]
mod tests;
