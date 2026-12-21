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

/// Automatic reruns of a failed install unit for the same merge, after its first run.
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
/// A failed run is `failed` with its invocation. The reserved revision in `runtime/current`
/// without the pending marker, which only a successful upgrade removes, confirms an install
/// of the same merge by any run once the unit is not running.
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
    let done = field("LoadState=") == Some("loaded")
        && active == Some("active")
        && field("SubState=") == Some("exited")
        && field("Result=") == Some("success")
        && field("ExecMainStatus=") == Some("0");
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
    let status = if done && installed {
        "installed"
    } else if busy {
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
        if let Some(id) = field("InvocationID=")
            .filter(|id| id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit()))
        {
            state["invocation"] = id.into();
        }
    }
    Ok(state)
}

/// The last lines the failed run wrote, or where to read them.
fn cause(journalctl: &Path, unit: &str, invocation: Option<&str>) -> String {
    let fallback = format!("cause unavailable; read journalctl --user -u {unit}");
    let Some(invocation) = invocation else {
        return fallback;
    };
    let mut command = Command::new(journalctl);
    command.args([
        "--user",
        &format!("_SYSTEMD_INVOCATION_ID={invocation}"),
        "--lines=3",
        "--output=cat",
        "--no-pager",
    ]);
    let text = super::bounded(command, b"")
        .ok()
        .and_then(|bytes| String::from_utf8(bytes).ok())
        .unwrap_or_default();
    let lines: Vec<&str> = text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    if lines.is_empty() {
        return fallback;
    }
    lines.join(" / ").chars().take(600).collect()
}

/// The failed runs already rerun for this reservation, oldest first, as (invocation, cause).
pub fn failures(store: &Path) -> Result<Vec<(String, String)>> {
    let (record, _, _) = reservation(store)?;
    Ok(record["retries"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|row| {
            Some((
                row["invocation"].as_str()?.to_owned(),
                row["cause"].as_str().unwrap_or("").to_owned(),
            ))
        })
        .collect())
}

/// Start requests for one failed run before it is held as a rerun that never started.
const REQUESTS: u64 = 3;

/// Observe the reserved install and rerun a failed unit for up to [`RETRIES`] failed runs. Each
/// failed invocation, its cause and every start request are recorded in the reservation before
/// the request, so a lost reply or a restart of this service never spends a second retry on the
/// same failure. `start` leaves a unit that already runs alone, so repeating a request for the
/// same failure cannot interrupt a rerun. A failure without an invocation, after the last retry,
/// or whose rerun never started after [`REQUESTS`] requests is `held`: only the reserved merge
/// installed by any run releases it.
pub fn supervise(store: &Path, systemctl: &Path, journalctl: &Path) -> Result<serde_json::Value> {
    let mut state = status(store, systemctl)?;
    if state["status"] != "failed" {
        return Ok(state);
    }
    let (mut record, unit, _) = reservation(store)?;
    let invocation = state["invocation"].as_str().map(str::to_owned);
    let mut rows = record["retries"].as_array().cloned().unwrap_or_default();
    state["retries"] = rows.len().into();
    let Some(invocation) = invocation else {
        state["cause"] = cause(journalctl, &unit, None).into();
        state["status"] = "held".into();
        return Ok(state);
    };
    let index = match rows.iter().position(|row| row["invocation"] == invocation) {
        Some(index) => index,
        None if rows.len() >= RETRIES => {
            state["cause"] = cause(journalctl, &unit, Some(&invocation)).into();
            state["status"] = "held".into();
            return Ok(state);
        }
        None => {
            let cause = cause(journalctl, &unit, Some(&invocation));
            rows.push(serde_json::json!({"invocation":invocation, "cause":cause, "requests":0}));
            rows.len() - 1
        }
    };
    state["cause"] = rows[index]["cause"].clone();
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

/// One notice per report and merge when the first failed run is rerun, and one when it is held.
/// Both derive from the durable reservation, so a pass that only sees the rerun succeed still
/// tells main about the failure.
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
    let mut notices = Vec::new();
    if let Some((invocation, cause)) = failures(store)?.into_iter().next() {
        notices.push(serde_json::json!({"key":key("failed"),"text":format!(
            "Automatic install of {sha} for report {} failed (unit {unit}, run {invocation}): {cause}. The queue reruns the same merge for up to {RETRIES} failed runs and posts again only if it stays held. Do not start a manual install while a rerun runs.",
            work.report)}));
    }
    if status["status"] == "held" {
        notices.push(serde_json::json!({"key":key("held"),"text":format!(
            "Automatic install of {sha} for report {} is held ({}, unit {unit}): {}. Run the install block of docs/Landing.md (Install the held merge) for the same merge, without its cleanup. Once runtime/current/revision is {sha} and runtime/upgrade-pending is gone, the queue confirms the install, removes its own holds and moves to the next report.",
            work.report, held_reason(status), status["cause"].as_str().unwrap_or(""))}));
    }
    Ok(notices.into())
}

/// Why a failed install is held, in words for main.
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
mod tests {
    use super::*;
    use std::{fs, os::unix::fs::symlink};

    fn fixture(path: &Path) {
        symlink(crate::process_support::fixture_binary(), path).unwrap();
    }

    fn unit(dir: &Path, state: &str, invocation: Option<&str>) {
        let id = invocation.map_or(String::new(), |id| format!("InvocationID={id}\n"));
        let text = match state {
            "failed" => {
                "LoadState=loaded\nActiveState=failed\nSubState=failed\nResult=exit-code\nExecMainStatus=2\n"
            }
            "running" => {
                "LoadState=loaded\nActiveState=active\nSubState=running\nResult=success\nExecMainStatus=0\n"
            }
            "activating" => {
                "LoadState=loaded\nActiveState=activating\nSubState=start\nResult=success\nExecMainStatus=0\n"
            }
            _ => panic!("unknown unit state"),
        };
        fs::write(dir.join("systemctl.out"), format!("{text}{id}")).unwrap();
    }

    fn restarts(dir: &Path) -> usize {
        fs::read_to_string(dir.join("systemctl.args"))
            .unwrap_or_default()
            .lines()
            .filter(|line| line.contains("--no-block start ac-landing-"))
            .count()
    }

    /// 2026-12-21: the failed unit was read as unknown for 45 minutes and only a restart of the
    /// same unit, not the manual install that had already succeeded, released the queue.
    #[test]
    fn a_failed_run_is_named_rerun_twice_held_and_released_by_a_manual_install() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path();
        let commit = "3".repeat(40);
        let unit_name = format!("ac-landing-{}", "a".repeat(32));
        fs::write(
            dir.join("landing-install.json"),
            serde_json::json!({"report":"r","commit":commit,"unit":unit_name,"review":{"reference":"kept"}}).to_string(),
        )
        .unwrap();
        let (ctl, journal) = (dir.join("systemctl"), dir.join("journalctl"));
        crate::process_support::fixture(&ctl, "unit-replay-systemctl");
        crate::process_support::fixture(&journal, "unit-replay-journalctl");
        fs::write(
            dir.join("journalctl.out"),
            "No such file or directory (os error 2)\nError: \"upgrade\" failed with exit status: 2\n./install.sh failed; inspect the install and its backup before retrying\n",
        )
        .unwrap();
        let (a, b, c) = ("a".repeat(32), "b".repeat(32), "c".repeat(32));
        unit(dir, "failed", Some(&a));
        let state = status(dir, &ctl).unwrap();
        assert_eq!(
            (state["status"].as_str(), state["invocation"].as_str()),
            (Some("failed"), Some(a.as_str()))
        );
        let first = supervise(dir, &ctl, &journal).unwrap();
        assert_eq!(
            (first["status"].as_str(), first["retries"].as_u64()),
            (Some("retrying"), Some(1))
        );
        assert!(
            first["cause"]
                .as_str()
                .unwrap()
                .starts_with("No such file or directory (os error 2) / Error:")
        );
        assert!(
            fs::read_to_string(dir.join("journalctl.args"))
                .unwrap()
                .contains(&format!("_SYSTEMD_INVOCATION_ID={a}"))
        );
        assert_eq!(restarts(dir), 1);
        // A pass that recorded the failure but never reached its request asks again without
        // counting a retry; `start` leaves a rerun that already began alone.
        let again = supervise(dir, &ctl, &journal).unwrap();
        assert_eq!(
            (again["status"].as_str(), again["retries"].as_u64()),
            (Some("retrying"), Some(1))
        );
        assert_eq!(restarts(dir), 2);
        // A rejected request is not an error: the pass still reports the failure for its notice.
        fs::write(dir.join("systemctl.reject"), "").unwrap();
        let rejected = supervise(dir, &ctl, &journal).unwrap();
        assert_eq!(
            (rejected["status"].as_str(), rejected["request"].as_str()),
            (Some("retrying"), Some("unknown"))
        );
        assert_eq!(restarts(dir), 3);
        // Requests that never start the unit end in a hold instead of asking forever.
        let stalled = supervise(dir, &ctl, &journal).unwrap();
        assert_eq!(stalled["status"], "held");
        assert_eq!(
            held_reason(&stalled),
            "3 rerun requests did not start the unit"
        );
        assert_eq!(restarts(dir), 3);
        fs::remove_file(dir.join("systemctl.reject")).unwrap();
        unit(dir, "failed", Some(&b));
        assert_eq!(supervise(dir, &ctl, &journal).unwrap()["retries"], 2);
        assert_eq!(restarts(dir), 4);
        unit(dir, "failed", Some(&c));
        let held = supervise(dir, &ctl, &journal).unwrap();
        assert_eq!(
            (held["status"].as_str(), held["retries"].as_u64()),
            (Some("held"), Some(2))
        );
        assert_eq!(held_reason(&held), "failed after 2 reruns");
        assert_eq!(restarts(dir), 4);
        let work = super::super::Work {
            task: "t".into(),
            report: "r".into(),
            commit: "c".into(),
        };
        let told = notices(dir, &work, &commit, &held).unwrap();
        let rows = told.as_array().unwrap();
        assert_eq!(rows.len(), 2);
        assert!(
            rows[0]["key"]
                .as_str()
                .unwrap()
                .starts_with("install-failed-")
        );
        assert!(
            rows[0]["text"]
                .as_str()
                .unwrap()
                .contains(&format!("run {a}): No such file"))
        );
        assert!(
            rows[1]["key"]
                .as_str()
                .unwrap()
                .starts_with("install-held-")
        );
        assert!(
            rows[1]["text"]
                .as_str()
                .unwrap()
                .contains("without its cleanup")
        );
        assert_eq!(
            notices(dir, &work, &commit, &first).unwrap()[0]["key"],
            rows[0]["key"]
        );
        let record: serde_json::Value =
            serde_json::from_slice(&fs::read(dir.join("landing-install.json")).unwrap()).unwrap();
        assert_eq!(record["review"]["reference"], "kept");
        let ids: Vec<String> = failures(dir)
            .unwrap()
            .into_iter()
            .map(|row| row.0)
            .collect();
        assert_eq!(ids, [a.clone(), b]);
        // A moved release link alone is not an install: the pending marker says the run did not end.
        fs::create_dir_all(dir.join("runtime/current")).unwrap();
        fs::write(dir.join("runtime/current/revision"), "5".repeat(40)).unwrap();
        assert_eq!(supervise(dir, &ctl, &journal).unwrap()["status"], "held");
        fs::write(dir.join("runtime/current/revision"), format!("{commit}\n")).unwrap();
        fs::write(dir.join("runtime/upgrade-pending"), format!("t {commit}\n")).unwrap();
        assert_eq!(supervise(dir, &ctl, &journal).unwrap()["status"], "held");
        fs::remove_file(dir.join("runtime/upgrade-pending")).unwrap();
        assert_eq!(
            supervise(dir, &ctl, &journal).unwrap()["status"],
            "installed"
        );
        assert_eq!(restarts(dir), 4);
        // A running unit is never confirmed early, whatever the link says.
        for state in ["running", "activating"] {
            unit(dir, state, Some(&a));
            assert_eq!(
                supervise(dir, &ctl, &journal).unwrap()["status"],
                "running",
                "{state}"
            );
        }
        fs::remove_file(&ctl).unwrap();
        assert_eq!(supervise(dir, &ctl, &journal).unwrap()["status"], "unknown");
    }

    #[test]
    fn a_failure_without_an_invocation_is_held_without_a_rerun() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path();
        fs::write(
            dir.join("landing-install.json"),
            serde_json::json!({"report":"r","commit":"4".repeat(40),"unit":format!("ac-landing-{}", "b".repeat(32))}).to_string(),
        )
        .unwrap();
        let ctl = dir.join("systemctl");
        crate::process_support::fixture(&ctl, "unit-replay-systemctl");
        unit(dir, "failed", None);
        let held = supervise(dir, &ctl, &dir.join("missing-journalctl")).unwrap();
        assert_eq!(held["status"], "held");
        assert!(
            held["cause"]
                .as_str()
                .unwrap()
                .starts_with("cause unavailable")
        );
        assert_eq!(restarts(dir), 0);
    }

    #[test]
    fn private_install_slot_detaches_only_the_worker_links() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join(".tools");
        let main = temp.path().join("main");
        fs::create_dir_all(root.join("lib")).unwrap();
        fs::create_dir(&main).unwrap();
        fs::write(main.join("bin"), "kept").unwrap();
        symlink(main.join("bin"), root.join("bin")).unwrap();
        private_tools(temp.path()).unwrap();
        assert!(!root.join("bin").is_symlink());
        assert!(root.join("lib").is_dir());
        assert_eq!(fs::read_to_string(main.join("bin")).unwrap(), "kept");
    }

    #[test]
    fn timed_out_unit_command_keeps_the_reservation_and_returns() {
        let temp = tempfile::tempdir().unwrap();
        let runner = temp.path().join("slow-systemd");
        fixture(&runner);
        let start = std::time::Instant::now();
        assert!(
            launch(
                temp.path(),
                "slow",
                temp.path(),
                &"1".repeat(40),
                Path::new("/fake/ac"),
                &runner
            )
            .is_err()
        );
        assert!(start.elapsed() < std::time::Duration::from_secs(5));
        assert!(temp.path().join("landing-install.json").exists());
        let start = std::time::Instant::now();
        assert_eq!(status(temp.path(), &runner).unwrap()["status"], "unknown");
        assert!(start.elapsed() < std::time::Duration::from_secs(5));
    }

    #[test]
    fn fake_unit_reserves_once_and_job_refuses_a_changed_checkout() {
        let temp = tempfile::tempdir().unwrap();
        let repo = temp.path().join("repo");
        fs::create_dir(&repo).unwrap();
        assert!(
            Command::new("git")
                .args(["init", "-q"])
                .current_dir(&repo)
                .status()
                .unwrap()
                .success()
        );
        fs::write(repo.join("input"), "one").unwrap();
        fixture(&repo.join("install.sh"));
        assert!(
            Command::new("git")
                .args(["add", "input", "install.sh"])
                .current_dir(&repo)
                .status()
                .unwrap()
                .success()
        );
        assert!(
            Command::new("git")
                .args([
                    "-c",
                    "user.name=Fixture",
                    "-c",
                    "user.email=f@example.test",
                    "commit",
                    "-qm",
                    "initial"
                ])
                .current_dir(&repo)
                .status()
                .unwrap()
                .success()
        );
        let rev = Command::new("git")
            .args(["rev-parse", "HEAD"])
            .current_dir(&repo)
            .output()
            .unwrap();
        let rev = String::from_utf8(rev.stdout).unwrap().trim().to_owned();
        job(&repo, &rev).unwrap();
        assert_eq!(fs::read_to_string(temp.path().join("ran")).unwrap(), rev);
        fs::write(repo.join("input"), "changed").unwrap();
        assert!(job(&repo, &rev).is_err());
        let fake = temp.path().join("systemd-run");
        let args = temp.path().join("args");
        fixture(&fake);
        let unit = launch(
            temp.path(),
            "report",
            &repo,
            &rev,
            Path::new("/fake/ac"),
            &fake,
        )
        .unwrap();
        let recorded = fs::read_to_string(args).unwrap();
        assert!(
            recorded.contains(&format!("--unit={unit}"))
                && recorded.contains("landing-install-job")
        );
        assert!(!unit.starts_with("agent-company-"));
        assert!(
            launch(
                temp.path(),
                "report",
                &repo,
                &rev,
                Path::new("/fake/ac"),
                &fake
            )
            .is_err()
        );
        let ctl = temp.path().join("unit-status");
        fixture(&ctl);
        assert_eq!(status(temp.path(), &ctl).unwrap()["status"], "unknown");
        fs::create_dir_all(temp.path().join("runtime/current")).unwrap();
        fs::write(temp.path().join("runtime/current/revision"), &rev).unwrap();
        assert_eq!(status(temp.path(), &ctl).unwrap()["status"], "installed");
        fs::remove_file(&ctl).unwrap();
        assert_eq!(status(temp.path(), &ctl).unwrap()["status"], "unknown");
    }
}
