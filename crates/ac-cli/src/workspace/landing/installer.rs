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

/// A missing or reset unit is unknown, never evidence that a launch did not run.
pub fn status(store: &Path, systemctl: &Path) -> Result<serde_json::Value> {
    let reservation: serde_json::Value =
        serde_json::from_slice(&std::fs::read(store.join("landing-install.json"))?)?;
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
        return Ok(serde_json::json!({"status":"unknown", "unit":unit}));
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
    Ok(serde_json::json!({"status":status, "unit":unit, "commit":commit}))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, os::unix::fs::symlink};

    fn fixture(path: &Path) {
        symlink(
            concat!(env!("CARGO_MANIFEST_DIR"), "/../../target/landing-fixture"),
            path,
        )
        .unwrap();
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
