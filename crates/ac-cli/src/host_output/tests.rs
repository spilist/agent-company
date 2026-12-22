use super::{HostFailure, Kind};
use std::{collections::BTreeSet, fs, path::Path};

const TOKEN: &str = "ghp_HostOutputSecret0123456789abcdefABCD";

#[test]
fn a_failing_child_reaches_shared_text_only_as_step_kind_exit_and_log_name() {
    let dir = tempfile::tempdir().unwrap();
    let logs = dir.path().join("host-output");
    let repo = std::process::Command::new("git")
        .args(["init", "-q"])
        .current_dir(dir.path())
        .status()
        .unwrap();
    assert!(repo.success());
    let output = std::process::Command::new("git")
        .args(["rev-parse", TOKEN])
        .current_dir(dir.path())
        .output()
        .unwrap();
    assert!(String::from_utf8_lossy(&output.stdout).contains(TOKEN));
    assert!(String::from_utf8_lossy(&output.stderr).contains(TOKEN));
    let raw = [output.stdout, output.stderr].concat();
    let heading = format!("git rev-parse in {}", dir.path().display());
    let failure = HostFailure::keep(
        &logs,
        "checkpoint lookup",
        output.status.code(),
        &heading,
        &raw,
    );
    let shared = [
        failure.to_string(),
        serde_json::to_string(&failure).unwrap(),
        format!("{failure:?}"),
    ];
    let home = dir.path().to_string_lossy().into_owned();
    for text in &shared {
        assert!(!text.contains(TOKEN) && !text.contains(&home), "{text}");
    }
    let value = serde_json::to_value(&failure).unwrap();
    assert_eq!(value["step"], "checkpoint lookup");
    assert_eq!(value["kind"], "other");
    assert_eq!(value["exit"], 128);
    assert_eq!(value["log"]["state"], "kept");
    let log = value["log"]["name"].as_str().unwrap();
    assert_eq!(
        shared[0],
        format!("checkpoint lookup failed, exit 128; raw output stays on this host as {log}")
    );
    let kept = logs.join(log);
    let text = fs::read_to_string(&kept).unwrap();
    assert!(text.starts_with(&heading) && text.contains(TOKEN), "{text}");
    use std::os::unix::fs::PermissionsExt;
    assert_eq!(
        fs::metadata(&kept).unwrap().permissions().mode() & 0o777,
        0o600
    );
    assert_eq!(
        fs::metadata(&logs).unwrap().permissions().mode() & 0o777,
        0o700
    );
}

#[test]
fn a_shared_or_redirected_log_directory_keeps_nothing_and_says_so() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let open = dir.path().join("open");
    fs::create_dir(&open).unwrap();
    fs::set_permissions(&open, fs::Permissions::from_mode(0o755)).unwrap();
    let target = dir.path().join("target");
    fs::create_dir(&target).unwrap();
    fs::set_permissions(&target, fs::Permissions::from_mode(0o700)).unwrap();
    let link = dir.path().join("link");
    std::os::unix::fs::symlink(&target, &link).unwrap();
    let file = dir.path().join("file");
    fs::write(&file, "").unwrap();
    for blocked in [&open, &link, &file] {
        let failure = HostFailure::keep(blocked, "screen build", None, "", TOKEN.as_bytes());
        assert_eq!(
            failure.to_string(),
            "screen build failed; raw output could not be kept on this host"
        );
    }
    assert_eq!(fs::read_dir(&open).unwrap().count(), 0);
    assert_eq!(fs::read_dir(&target).unwrap().count(), 0);
    let quiet = HostFailure::keep(&target, "git merge-base", Some(1), "git merge-base", b"\n");
    assert_eq!(
        quiet.to_string(),
        "git merge-base failed, exit 1; it printed nothing"
    );
    assert_eq!(fs::read_dir(&target).unwrap().count(), 0);
}

#[test]
fn the_host_keeps_only_the_newest_logs() {
    let dir = tempfile::tempdir().unwrap();
    let logs = dir.path().join("host-output");
    let count = || fs::read_dir(&logs).unwrap().count();
    let keep = |n: usize| {
        HostFailure::keep(
            &logs,
            "git show",
            Some(128),
            "",
            format!("fatal: {n}").as_bytes(),
        )
    };
    let first = serde_json::to_value(keep(0)).unwrap()["log"]["name"].clone();
    let old = fs::File::options()
        .write(true)
        .open(logs.join(first.as_str().unwrap()))
        .unwrap();
    old.set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(1))
        .unwrap();
    fs::write(logs.join("host-output-notes.txt"), "kept by hand").unwrap();
    fs::write(logs.join("host-output-0000.log"), "not generated").unwrap();
    for n in 1..200 {
        keep(n);
    }
    assert_eq!(count(), 202);
    assert!(logs.join(first.as_str().unwrap()).exists());
    keep(200);
    assert_eq!(count(), 202);
    assert!(!logs.join(first.as_str().unwrap()).exists());
    assert!(
        logs.join("host-output-notes.txt").exists() && logs.join("host-output-0000.log").exists()
    );
}

#[test]
fn concurrent_failures_each_get_their_own_log_and_the_cap_holds() {
    let dir = tempfile::tempdir().unwrap();
    let logs = dir.path().join("host-output");
    let names: Vec<String> = std::thread::scope(|scope| {
        let workers: Vec<_> = (0..8)
            .map(|worker| {
                let logs = &logs;
                scope.spawn(move || {
                    (0..30)
                        .map(|n| {
                            let raw = format!("fatal: {worker} {n}");
                            let failure =
                                HostFailure::keep(logs, "git fetch", Some(1), "", raw.as_bytes());
                            serde_json::to_value(&failure).unwrap()["log"]["name"]
                                .as_str()
                                .unwrap()
                                .to_owned()
                        })
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        workers
            .into_iter()
            .flat_map(|w| w.join().unwrap())
            .collect()
    });
    let unique: BTreeSet<_> = names.iter().collect();
    assert_eq!(unique.len(), 240);
    let left: Vec<_> = fs::read_dir(&logs).unwrap().flatten().collect();
    assert!(left.len() <= 200);
    assert!(
        left.iter()
            .all(|e| e.file_name().to_string_lossy().starts_with("host-output-"))
    );
}

#[test]
fn a_repeated_failure_shares_the_same_text_and_keeps_one_log() {
    let dir = tempfile::tempdir().unwrap();
    let logs = dir.path().join("host-output");
    let keep = |heading: &str| {
        HostFailure::keep(&logs, "git show", Some(128), heading, b"fatal: bad object")
    };
    let (once, again) = (keep("git show x"), keep("git show x"));
    assert_eq!(once.to_string(), again.to_string());
    assert_eq!(fs::read_dir(&logs).unwrap().count(), 1);
    assert_ne!(once.to_string(), keep("git show y").to_string());
}

#[test]
fn a_relative_state_root_keeps_nothing() {
    let failure = HostFailure::keep(
        Path::new("relative/host-output"),
        "git show",
        None,
        "",
        b"x",
    );
    assert_eq!(
        failure.to_string(),
        "git show failed; raw output could not be kept on this host"
    );
    assert!(!Path::new("relative").exists());
}

#[test]
fn an_uncommitted_slot_reading_counts_entries_without_naming_them() {
    let dir = tempfile::tempdir().unwrap();
    let repo = std::process::Command::new("git")
        .args(["init", "-q"])
        .current_dir(dir.path())
        .status()
        .unwrap();
    assert!(repo.success());
    fs::write(dir.path().join(TOKEN), "").unwrap();
    fs::write(dir.path().join("other"), "").unwrap();
    assert!(
        crate::slots::uncommitted(dir.path())
            .unwrap()
            .contains(TOKEN)
    );
    assert_eq!(crate::slots::uncommitted_count(dir.path()).unwrap(), 2);
    let reading = crate::workspace::worker::reclaim::dirty_summary("w", dir.path()).unwrap();
    assert_eq!(
        reading,
        "Worker w ended with 2 uncommitted changes in its slot"
    );
}

#[test]
fn a_failed_slot_git_call_shares_no_stderr_path_or_arguments() {
    let dir = tempfile::Builder::new().prefix(TOKEN).tempdir().unwrap();
    let logs = dir.path().join("logs");
    let absent = dir.path().join("absent");
    let error = crate::slots::git::git_logged(&logs, &absent, &["rev-parse", "--verify", "HEAD"])
        .unwrap_err()
        .to_string();
    assert!(!error.contains(TOKEN), "{error}");
    assert!(error.starts_with("git rev-parse failed, a file or directory was missing, exit 128; raw output stays on this host as host-output-"), "{error}");
    let log = fs::read_dir(&logs).unwrap().next().unwrap().unwrap().path();
    let kept = fs::read_to_string(log).unwrap();
    assert!(
        kept.starts_with("git rev-parse --verify HEAD in ") && kept.contains(TOKEN),
        "{kept}"
    );
}

#[test]
fn failure_kinds_use_the_installer_vocabulary() {
    for (raw, kind) in [
        (
            "fatal: cannot open x: No such file or directory",
            Kind::Missing,
        ),
        ("Permission denied (os error 13)", Kind::Denied),
        ("write failed: No space left on device", Kind::Space),
        ("fork: Cannot allocate memory", Kind::Memory),
        ("fatal: Could not resolve host: github.com", Kind::Network),
        ("error: tests failed", Kind::Other),
    ] {
        assert_eq!(Kind::of(raw), kind, "{raw}");
    }
}
