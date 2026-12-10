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
    let mut reservation = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(store.join("landing-install.json"))?;
    let record =
        serde_json::json!({"report":report,"commit":commit,"checkout":checkout,"unit":unit});
    reservation.write_all(serde_json::to_string(&record)?.as_bytes())?;
    reservation.sync_all()?;
    std::fs::File::open(store)?.sync_all()?;
    let status = Command::new(systemd_run)
        .args(["--user", "--property=RemainAfterExit=yes"])
        .arg(format!("--unit={unit}"))
        .arg(format!(
            "--setenv=AC_STORE={}",
            store.canonicalize()?.display()
        ))
        .arg(ac)
        .args(["workspace", "landing-install-job"])
        .arg(&checkout)
        .arg(commit)
        .status()?;
    if !status.success() {
        return Err(
            "Installer launch outcome is unknown; inspect its reservation and unit before retrying"
                .into(),
        );
    }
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
    let output = Command::new(systemctl)
        .args([
            "--user",
            "show",
            "--property=LoadState",
            "--property=ActiveState",
            "--property=Result",
            "--property=ExecMainStatus",
            unit,
        ])
        .output()?;
    if !output.status.success() {
        return Ok(serde_json::json!({"status":"unknown", "unit":unit}));
    }
    let text = String::from_utf8(output.stdout)?;
    let field = |name: &str| text.lines().find_map(|line| line.strip_prefix(name));
    let done = field("LoadState=") == Some("loaded")
        && field("ActiveState=") == Some("active")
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
    use std::{fs, os::unix::fs::PermissionsExt};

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
