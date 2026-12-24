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
    let held = supervise(dir, &ctl).unwrap();
    assert_eq!(held["status"], "held");
    assert!(
        held["cause"]
            .as_str()
            .unwrap()
            .starts_with("cause unavailable")
    );
    assert_eq!(restarts(dir), 0);
    let work = super::super::Work {
        task: "t".into(),
        report: "r".into(),
        commit: "c".into(),
    };
    let told = notices(dir, &work, &"4".repeat(40), &held).unwrap();
    assert_eq!(told.as_array().unwrap().len(), 1);
    assert!(
        told[0]["text"]
            .as_str()
            .unwrap()
            .contains("systemd named no run to rerun")
    );
}

#[test]
fn timed_out_unit_command_keeps_the_reservation_and_returns() {
    let temp = tempfile::tempdir().unwrap();
    let runner = temp.path().join("slow-systemd");
    fixture(&runner);
    let start = std::time::Instant::now();
    assert!(
        launch_reviewed(
            temp.path(),
            "slow",
            temp.path(),
            &"1".repeat(40),
            Path::new("/fake/ac"),
            &runner,
            None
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
                concat!("user.email=f@", "example.test"),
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
    let unit = launch_reviewed(
        temp.path(),
        "report",
        &repo,
        &rev,
        Path::new("/fake/ac"),
        &fake,
        None,
    )
    .unwrap();
    let recorded = fs::read_to_string(args).unwrap();
    assert!(
        recorded.contains(&format!("--unit={unit}")) && recorded.contains("landing-install-job")
    );
    assert!(!unit.starts_with("agent-company-"));
    assert!(
        launch_reviewed(
            temp.path(),
            "report",
            &repo,
            &rev,
            Path::new("/fake/ac"),
            &fake,
            None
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

#[test]
fn source_diagnostic_stays_private_and_summary_is_scoped_to_invocation() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    let runtime = dir.join("runtime");
    fs::create_dir(&runtime).unwrap();
    let invocation = "a".repeat(32);
    fs::write(
        runtime.join(format!("landing-install-diagnostic-{invocation}")),
        "pnpm install: ERR_PNPM network ECONNRESET token=SYNTHETIC",
    )
    .unwrap();
    let path = runtime.join(format!("landing-install-summary-{invocation}"));
    let line = "pnpm install --frozen-lockfile\t1\n";
    for size in [512, 513] {
        let prefix = "x".repeat(size - line.len() - 1);
        fs::write(&path, format!("{prefix}\n{line}")).unwrap();
        let result = cause(dir, &invocation, None);
        assert!(!result.contains("token=SYNTHETIC"));
        assert_eq!(
            result.contains("pnpm install --frozen-lockfile (exit status 1)"),
            size == 512
        );
    }
    fs::write(
        path,
        format!("SYNTHETIC\t2\n{line}formal verification\tunknown\ncargo build\t2"),
    )
    .unwrap();
    let result = cause(dir, &invocation, None);
    assert!(result.starts_with(
        "pnpm install --frozen-lockfile (exit status 1), formal verification (exit status unavailable)."
    ));
    assert!(!result.contains("SYNTHETIC"));
    assert!(!cause(dir, &"b".repeat(32), None).contains("pnpm"));
}

#[test]
fn failure_kind_separates_the_same_exit_status_without_raw_text() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    let runtime = dir.join("runtime");
    fs::create_dir(&runtime).unwrap();
    let id = "a".repeat(32);
    let path = runtime.join(format!("landing-install-summary-{id}"));
    let causes = [
        "missing", "denied", "space", "memory", "network", "other", "",
    ]
    .map(|kind| {
        fs::write(&path, format!("workspace upgrade\t1\t{kind}\n")).unwrap();
        cause(dir, &id, None)
    });
    assert!(
        causes[0].contains("workspace upgrade (exit status 1, a file or directory was missing)")
    );
    assert!(causes[1].contains("(exit status 1, permission was denied)"));
    assert_eq!(
        causes[..6]
            .iter()
            .collect::<std::collections::HashSet<_>>()
            .len(),
        6
    );
    assert_eq!(causes[5], causes[6]);
    assert!(causes[5].contains("workspace upgrade (exit status 1)."));
    fs::write(&path, "workspace upgrade\t1\t/srv/alice token=SYNTHETIC\n").unwrap();
    let result = cause(dir, &id, None);
    assert!(!result.contains("alice") && !result.contains("SYNTHETIC"));
    assert!(result.contains("workspace upgrade (exit status 1)."));
}
