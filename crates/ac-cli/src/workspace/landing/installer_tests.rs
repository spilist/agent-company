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
    let ctl = dir.join("systemctl");
    crate::process_support::fixture(&ctl, "unit-replay-systemctl");
    let (a, b, c) = ("a".repeat(32), "b".repeat(32), "c".repeat(32));
    unit(dir, "failed", Some(&a));
    let state = status(dir, &ctl).unwrap();
    assert_eq!(
        (state["status"].as_str(), state["invocation"].as_str()),
        (Some("failed"), Some(a.as_str()))
    );
    let first = supervise(dir, &ctl).unwrap();
    assert_eq!(
        (first["status"].as_str(), first["retries"].as_u64()),
        (Some("retrying"), Some(1))
    );
    assert!(first["cause"].as_str().unwrap().starts_with(&format!(
        "step unavailable (the unit exited with status 2). Read journalctl --user _SYSTEMD_INVOCATION_ID={a}"
    )));
    let path = dir.join("landing-install.json");
    let mut legacy: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    legacy["retries"][0]["cause"] = "token=SYNTHETIC".into();
    legacy["checkout"] = "/private/SYNTHETIC".into();
    fs::write(path, legacy.to_string()).unwrap();
    assert_eq!(restarts(dir), 1);
    let again = supervise(dir, &ctl).unwrap();
    assert_eq!(
        (again["status"].as_str(), again["retries"].as_u64()),
        (Some("retrying"), Some(1))
    );
    assert_eq!(again["cause"], first["cause"]);
    assert_eq!(restarts(dir), 2);
    fs::write(dir.join("systemctl.reject"), "").unwrap();
    let rejected = supervise(dir, &ctl).unwrap();
    assert_eq!(
        (rejected["status"].as_str(), rejected["request"].as_str()),
        (Some("retrying"), Some("unknown"))
    );
    assert_eq!(restarts(dir), 3);
    let stalled = supervise(dir, &ctl).unwrap();
    assert_eq!(stalled["status"], "held");
    assert_eq!(
        held_reason(&stalled),
        "3 rerun requests did not start the unit"
    );
    assert_eq!(restarts(dir), 3);
    fs::remove_file(dir.join("systemctl.reject")).unwrap();
    unit(dir, "failed", Some(&b));
    assert_eq!(supervise(dir, &ctl).unwrap()["retries"], 2);
    assert_eq!(restarts(dir), 4);
    unit(dir, "failed", Some(&c));
    let held = supervise(dir, &ctl).unwrap();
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
    assert!(!told.to_string().contains("SYNTHETIC"));
    let rows = told.as_array().unwrap();
    assert_eq!(rows.len(), 2);
    assert!(
        rows[0]["key"]
            .as_str()
            .unwrap()
            .starts_with("install-failed-")
    );
    assert!(rows[0]["text"].as_str().unwrap().contains(&format!(
        "run {a}): step unavailable (the unit exited with status 2)"
    )));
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
    assert_eq!(record["retries"][0]["invocation"], a);
    assert_eq!(record["retries"][1]["invocation"], b);
    fs::create_dir_all(dir.join("runtime/current")).unwrap();
    fs::write(dir.join("runtime/current/revision"), "5".repeat(40)).unwrap();
    assert_eq!(supervise(dir, &ctl).unwrap()["status"], "held");
    fs::write(dir.join("runtime/current/revision"), format!("{commit}\n")).unwrap();
    fs::write(dir.join("runtime/upgrade-pending"), format!("t {commit}\n")).unwrap();
    assert_eq!(supervise(dir, &ctl).unwrap()["status"], "held");
    fs::remove_file(dir.join("runtime/upgrade-pending")).unwrap();
    assert_eq!(supervise(dir, &ctl).unwrap()["status"], "installed");
    assert_eq!(restarts(dir), 4);
    for state in ["running", "activating"] {
        unit(dir, state, Some(&a));
        assert_eq!(
            supervise(dir, &ctl).unwrap()["status"],
            "running",
            "{state}"
        );
    }
    fs::remove_file(&ctl).unwrap();
    assert_eq!(supervise(dir, &ctl).unwrap()["status"], "unknown");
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
        recorded.contains(&format!("--unit={unit}")) && recorded.contains("landing-install-job")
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

#[test]
fn source_diagnostic_stays_private_and_summary_is_scoped_to_invocation() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    let runtime = dir.join("runtime");
    fs::create_dir(&runtime).unwrap();
    let invocation = "a".repeat(32);
    fs::write(
        runtime.join(format!("landing-install-diagnostic-{invocation}")),
        "npm ci: npm ERR! network ECONNRESET token=SYNTHETIC",
    )
    .unwrap();
    let path = runtime.join(format!("landing-install-summary-{invocation}"));
    let line = "npm ci --ignore-scripts\t1\n";
    for size in [512, 513] {
        let prefix = "x".repeat(size - line.len() - 1);
        fs::write(&path, format!("{prefix}\n{line}")).unwrap();
        let result = cause(dir, &invocation, None);
        assert!(!result.contains("token=SYNTHETIC"));
        assert_eq!(
            result.contains("npm ci --ignore-scripts (exit status 1)"),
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
        "npm ci --ignore-scripts (exit status 1), formal verification (exit status unavailable)."
    ));
    assert!(!result.contains("SYNTHETIC"));
    assert!(!cause(dir, &"b".repeat(32), None).contains("npm"));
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
