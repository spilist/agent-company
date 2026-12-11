//! Standalone installation job. The caller must run it in a separate supervised unit, not as a
//! child of the workspace service that `make upgrade` stops. This module does not enqueue units.
use super::Result;
use std::{path::Path, process::Command};

/// Refuse a moved or dirty checkout immediately before executing the upgrade.
pub fn job(checkout: &Path, commit: &str, make: &Path) -> Result<()> {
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
    if !Command::new(make)
        .current_dir(checkout)
        .arg("upgrade")
        .status()?
        .success()
    {
        return Err(
            "make upgrade failed; inspect the install and its backup before retrying".into(),
        );
    }
    Ok(())
}

/// Recheck the durable report fence at the actual job boundary. Database triggers keep the
/// task and its mission unchanged until the supervisor confirms installation.
pub fn fenced_job(store: &Path, checkout: &Path, commit: &str, make: &Path) -> Result<()> {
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
    job(checkout, commit, make)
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
    let record = serde_json::json!({"report":report,"commit":commit,"checkout":checkout,"unit":unit,"settings":settings,"path":path});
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

/// A missing or reset unit is unknown, never evidence that a launch did not run.
pub fn status(store: &Path, systemctl: &Path) -> Result<serde_json::Value> {
    let reservation_path = store.join("landing-install.json");
    if !reservation_path.exists() {
        let installed = std::fs::read_to_string(store.join("runtime/current/revision"))
            .ok()
            .map(|value| value.trim().to_owned());
        let extension = std::fs::read(store.join("extension-sync.json"))
            .ok()
            .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok())
            .filter(|value| installed.as_deref() == value["revision"].as_str())
            .unwrap_or(serde_json::Value::Null);
        let status = if extension.is_null() {
            "unknown"
        } else {
            "installed"
        };
        return Ok(serde_json::json!({"status":status, "extension":extension}));
    }
    let reservation: serde_json::Value = serde_json::from_slice(&std::fs::read(reservation_path)?)?;
    let unit = reservation["unit"]
        .as_str()
        .ok_or("Invalid installer reservation")?;
    let commit = reservation["commit"]
        .as_str()
        .filter(|s| super::oid(s))
        .ok_or("Invalid installer reservation")?;
    if !unit.starts_with("ac-landing-") || !unit[11..].bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("Invalid installer unit".into());
    }
    let extension = std::fs::read(store.join("extension-sync.json"))
        .ok()
        .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok())
        .filter(|value| value["revision"].as_str() == Some(commit))
        .unwrap_or(serde_json::Value::Null);
    let mut command = Command::new(systemctl);
    command.args([
        "--user",
        "show",
        "--property=LoadState",
        "--property=ActiveState",
        "--property=SubState",
        "--property=Result",
        "--property=ExecMainStatus",
        unit,
    ]);
    let Ok(bytes) = super::bounded(command, b"") else {
        return Ok(serde_json::json!({"status":"unknown", "unit":unit, "extension":extension}));
    };
    let text = String::from_utf8(bytes)?;
    let field = |name: &str| text.lines().find_map(|line| line.strip_prefix(name));
    let done = field("LoadState=") == Some("loaded")
        && field("ActiveState=") == Some("active")
        && field("SubState=") == Some("exited")
        && field("Result=") == Some("success")
        && field("ExecMainStatus=") == Some("0");
    let installed = std::fs::read_to_string(store.join("runtime/current/revision"))
        .ok()
        .is_some_and(|value| value.trim() == commit);
    let status = if done && installed {
        "installed"
    } else if field("ActiveState=") == Some("activating") {
        "running"
    } else {
        "unknown"
    };
    Ok(serde_json::json!({"status":status, "unit":unit, "commit":commit, "extension":extension}))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, os::unix::fs::PermissionsExt};

    #[test]
    fn timed_out_unit_command_keeps_the_reservation_and_returns() {
        let temp = tempfile::tempdir().unwrap();
        let runner = temp.path().join("slow-systemd");
        fs::write(&runner, "#!/bin/sh\nsleep 10 &\nwait\n").unwrap();
        fs::set_permissions(&runner, fs::Permissions::from_mode(0o700)).unwrap();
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
    fn status_names_the_extension_gap_without_blocking_install() {
        let temp = tempfile::tempdir().unwrap();
        let store = temp.path().join("store");
        fs::create_dir_all(&store).unwrap();
        let commit = "a".repeat(40);
        fs::write(
            store.join("landing-install.json"),
            serde_json::json!({"unit":"ac-landing-abc", "commit":commit, "report":"r", "checkout":"/x", "settings":"/y", "path":"/z"}).to_string(),
        )
        .unwrap();
        let failing = temp.path().join("failing");
        fs::write(&failing, "#!/bin/sh\nexit 1\n").unwrap();
        fs::set_permissions(&failing, fs::Permissions::from_mode(0o700)).unwrap();
        fs::write(
            store.join("extension-sync.json"),
            serde_json::json!({"revision":commit, "result":"failed", "lines":["gap"]}).to_string(),
        )
        .unwrap();
        let seen = status(&store, &temp.path().join("failing")).unwrap();
        assert_eq!(seen["extension"]["result"], "failed");
        fs::write(
            store.join("extension-sync.json"),
            serde_json::json!({"revision":"b".repeat(40), "result":"synced"}).to_string(),
        )
        .unwrap();
        let gone = status(&store, &temp.path().join("failing")).unwrap();
        assert_eq!(gone["extension"], serde_json::Value::Null);
        fs::write(store.join("extension-sync.json"), "torn").unwrap();
        let torn = status(&store, &temp.path().join("failing")).unwrap();
        assert_eq!(torn["extension"], serde_json::Value::Null);
        fs::remove_file(store.join("landing-install.json")).unwrap();
        fs::write(
            store.join("extension-sync.json"),
            serde_json::json!({"revision":commit, "result":"changed", "reload_needed":true})
                .to_string(),
        )
        .unwrap();
        let stale = status(&store, &temp.path().join("failing")).unwrap();
        assert_eq!(stale["status"], "unknown");
        assert_eq!(stale["extension"], serde_json::Value::Null);
        fs::create_dir_all(store.join("runtime/current")).unwrap();
        fs::write(store.join("runtime/current/revision"), commit.clone()).unwrap();
        let kept = status(&store, &temp.path().join("failing")).unwrap();
        assert_eq!(kept["status"], "installed");
        assert_eq!(kept["extension"]["revision"], commit);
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
        assert!(
            Command::new("git")
                .args(["add", "input"])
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
        let make = temp.path().join("make");
        let ran = temp.path().join("ran");
        fs::write(
            &make,
            format!("#!/bin/sh\nprintf '%s' \"$1\" > '{}'\n", ran.display()),
        )
        .unwrap();
        fs::set_permissions(&make, fs::Permissions::from_mode(0o700)).unwrap();
        job(&repo, &rev, &make).unwrap();
        assert_eq!(fs::read_to_string(&ran).unwrap(), "upgrade");
        fs::write(repo.join("input"), "changed").unwrap();
        assert!(job(&repo, &rev, &make).is_err());
        let fake = temp.path().join("systemd-run");
        let args = temp.path().join("args");
        fs::write(
            &fake,
            format!("#!/bin/sh\nprintf '%s\\n' \"$@\" > '{}'\n", args.display()),
        )
        .unwrap();
        fs::set_permissions(&fake, fs::Permissions::from_mode(0o700)).unwrap();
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
        let ctl = temp.path().join("systemctl");
        fs::write(&ctl, "#!/bin/sh\nprintf 'LoadState=loaded\nActiveState=active\nSubState=exited\nResult=success\nExecMainStatus=0\n'\n").unwrap();
        fs::set_permissions(&ctl, fs::Permissions::from_mode(0o700)).unwrap();
        assert_eq!(status(temp.path(), &ctl).unwrap()["status"], "unknown");
        fs::create_dir_all(temp.path().join("runtime/current")).unwrap();
        fs::write(temp.path().join("runtime/current/revision"), &rev).unwrap();
        assert_eq!(status(temp.path(), &ctl).unwrap()["status"], "installed");
        fs::write(&ctl, "#!/bin/sh\nexit 1\n").unwrap();
        assert_eq!(status(temp.path(), &ctl).unwrap()["status"], "unknown");
    }
}
