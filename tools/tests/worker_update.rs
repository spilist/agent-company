mod worker_support;

use std::{fs, os::unix::fs::symlink, path::Path, process::Command};
use worker_support::{Busy, Fixture, fake, text};

#[test]
fn check_and_real_failures_exit_one() {
    let fixture = Fixture::new();
    let ac = fixture.ac.to_str().unwrap();
    let checked = fixture.run(&["--check", ac, "pi", "agy", "codex"], &[]);
    let (out, _) = text(&checked);
    assert_eq!(checked.status.code(), Some(0));
    assert!(out.contains("pi checked before=1.0.0 after=1.0.0 worker=1.10.0"));
    assert_eq!(out.matches("recognized=true").count(), 3);

    let unrecognized = fixture.run(
        &["--check", ac, "pi", "agy"],
        &[("FAKE_UNRECOGNIZED", "agy")],
    );
    let (out, err) = text(&unrecognized);
    assert_eq!(unrecognized.status.code(), Some(1));
    assert!(out.contains("agy recognized=false"));
    assert!(err.contains("worker update needs attention"));

    let credit = fixture.run(&["--check", ac, "pi"], &[("FAKE_MISSING_CREDIT", "1")]);
    let (_, err) = text(&credit);
    assert_eq!(credit.status.code(), Some(1));
    assert!(err.contains("pi missing credit observation"));

    let malformed = fixture.run(&["--check", ac, "pi"], &[("FAKE_BAD_CREDIT", "1")]);
    let (_, err) = text(&malformed);
    assert_eq!(malformed.status.code(), Some(1));
    assert!(err.contains("pi missing credit observation"));

    let failed = fixture.run(&[ac, "pi"], &[("FAKE_FAIL_PI", "1")]);
    let (_, err) = text(&failed);
    assert_eq!(failed.status.code(), Some(1));
    assert!(err.contains("pi CLI update failed"));
    assert_eq!(fixture.release_dirs(), 0);
}

#[test]
fn worker_pi_resident_does_not_block_or_change_personal_pi() {
    let fixture = Fixture::new();
    let busy = Busy::new(true);
    fixture.mark("pi", busy.0.id());
    let ac = fixture.ac.to_str().unwrap();
    let output = fixture.run(
        &[ac, "pi"],
        &[
            ("PI_SELF_UPDATE_COMMAND", "/override"),
            ("NODE_OPTIONS", "--require bad.mjs"),
            ("AC_WORKER_PI", "1"),
            ("AC_OVERLORD", "http://127.0.0.1:7399"),
            ("OPENGATEWAY_API_KEY", "secret"),
        ],
    );
    let (out, err) = text(&output);
    assert_eq!(output.status.code(), Some(0), "{out}\n{err}");
    assert!(out.contains("pi updated before=1.0.0 after=1.1.0 worker=1.10.0"));
    assert_eq!(fixture.release_dirs(), 1);
    let env_log = fs::read_to_string(&fixture.update_log).unwrap();
    for absent in [
        "PI_SELF_UPDATE_COMMAND=",
        "NODE_OPTIONS=",
        "AC_WORKER_PI=",
        "AC_OVERLORD=",
        "OPENGATEWAY_API_KEY=",
    ] {
        assert!(env_log.contains(&format!("{absent}\n")), "{env_log}");
    }
    assert!(!env_log.contains(&fixture.worker_config.to_string_lossy().to_string()));
    let personal = Command::new(&fixture.personal_path)
        .arg("--version")
        .output()
        .unwrap();
    assert_eq!(String::from_utf8_lossy(&personal.stdout).trim(), "1.1.0");
    let old = fixture
        .personal_prefix
        .join("lib/node_modules/@earendil-works/pi-coding-agent/VERSION");
    assert_eq!(fs::read_to_string(old).unwrap(), "1.0.0\n");
    let worker = fixture.worker_bin.join("pi");
    let version = Command::new(worker).arg("--version").output().unwrap();
    assert_eq!(String::from_utf8_lossy(&version.stdout).trim(), "1.10.0");
    assert_eq!(
        fs::read_to_string(fixture.worker_config.join("settings.json")).unwrap(),
        "worker-config-sentinel"
    );
    assert_eq!(
        fs::read_to_string(&fixture.worker_asset).unwrap(),
        "worker-asset-sentinel"
    );
}

#[test]
fn personal_pi_busy_defers_repeats_is_observable_and_resumes() {
    let fixture = Fixture::new();
    let busy = Busy::new(false);
    fixture.mark("pi", busy.0.id());
    let ac = fixture.ac.to_str().unwrap();
    let first = fixture.run(&["--check", ac, "pi"], &[]);
    assert_eq!(first.status.code(), Some(0));
    let first = fixture.run(&[ac, "pi"], &[]);
    let (out, err) = text(&first);
    assert_eq!(first.status.code(), Some(75), "{out}\n{err}");
    assert!(out.contains("pi deferred-busy before=1.0.0 after=1.0.0 worker=1.10.0"));
    assert!(out.contains("pi deferrals=1"));
    assert_eq!(fixture.release_dirs(), 0);
    let second = fixture.run(&[ac, "pi"], &[]);
    let (out, _) = text(&second);
    assert_eq!(second.status.code(), Some(75));
    assert!(out.contains("pi deferrals=2"));
    drop(busy);
    fixture.clear();
    let resumed = fixture.run(&[ac, "pi"], &[]);
    let (out, err) = text(&resumed);
    assert_eq!(resumed.status.code(), Some(0), "{out}\n{err}");
    assert!(out.contains("pi updated before=1.0.0 after=1.1.0 worker=1.10.0"));
    assert_eq!(fixture.release_dirs(), 1);
    let skipped = fixture.run(&[ac, "pi"], &[]);
    let (out, _) = text(&skipped);
    assert_eq!(skipped.status.code(), Some(0));
    assert!(out.contains("worker updates not due"));
}

#[test]
fn full_budget_defers_and_updater_errors_keep_exit_one() {
    let fixture = Fixture::new();
    let ac = fixture.ac.to_str().unwrap();
    let before = fs::canonicalize(&fixture.personal_path).unwrap();
    let full = fixture.run(&[ac, "pi"], &[("AC_PERSONAL_PI_RELEASE_BYTES", "1")]);
    let (out, err) = text(&full);
    assert_eq!(full.status.code(), Some(75), "{out}\n{err}");
    assert!(out.contains("pi deferred-full"));
    assert_eq!(fixture.release_dirs(), 0);
    assert_eq!(fs::canonicalize(&fixture.personal_path).unwrap(), before);
    fs::remove_file(&fixture.state).unwrap();
    let fail_agy = fixture.run(&[ac, "agy", "codex"], &[("FAKE_FAIL_AGY", "1")]);
    let (out, err) = text(&fail_agy);
    assert_eq!(fail_agy.status.code(), Some(1), "{out}\n{err}");
    assert!(err.contains("agy CLI update failed"));
    let agy_version = fixture.path_dir.join(".agy.version");
    assert_eq!(fs::read_to_string(agy_version).unwrap(), "1.0.0\n");
    let codex_version = fixture.path_dir.join(".codex.version");
    assert_eq!(fs::read_to_string(codex_version).unwrap(), "1.1.0\n");
    assert!(fixture.temp.path().exists());
    assert!(Path::new(&fixture.home).exists());
}

#[test]
fn shared_cli_busy_defers_repeats_and_updates_after_idle() {
    let fixture = Fixture::new();
    let busy = Busy::new(false);
    fixture.mark("agy", busy.0.id());
    let ac = fixture.ac.to_str().unwrap();
    let first = fixture.run(&[ac, "agy"], &[]);
    let (out, err) = text(&first);
    assert_eq!(first.status.code(), Some(75), "{out}\n{err}");
    assert!(out.contains("agy deferred-busy before=1.0.0 after=1.0.0 worker=1.0.0"));
    assert!(out.contains("agy deferrals=1"));
    let second = fixture.run(&[ac, "agy"], &[]);
    let (out, _) = text(&second);
    assert_eq!(second.status.code(), Some(75));
    assert!(out.contains("agy deferrals=2"));
    assert_eq!(
        fs::read_to_string(fixture.path_dir.join(".agy.version")).unwrap(),
        "1.0.0\n"
    );
    drop(busy);
    fixture.clear();
    let resumed = fixture.run(&[ac, "agy"], &[]);
    let (out, err) = text(&resumed);
    assert_eq!(resumed.status.code(), Some(0), "{out}\n{err}");
    assert!(out.contains("agy updated before=1.0.0 after=1.1.0 worker=1.1.0"));
    assert_eq!(
        fs::read_to_string(fixture.path_dir.join(".agy.version")).unwrap(),
        "1.1.0\n"
    );
    assert_eq!(
        fs::read_to_string(fixture.path_dir.join(".codex.version")).unwrap(),
        "1.0.0\n"
    );
}

#[test]
fn deferred_target_does_not_repeat_already_updated_targets() {
    let fixture = Fixture::new();
    let busy = Busy::new(false);
    fixture.mark("pi", busy.0.id());
    let ac = fixture.ac.to_str().unwrap();
    let first = fixture.run(&[ac, "pi", "agy"], &[]);
    let (out, err) = text(&first);
    assert_eq!(first.status.code(), Some(75), "{out}\n{err}");
    assert!(out.contains("pi deferred-busy"));
    assert!(out.contains("agy updated before=1.0.0 after=1.1.0"));
    let second = fixture.run(&[ac, "pi", "agy"], &[]);
    let (out, err) = text(&second);
    assert_eq!(second.status.code(), Some(75), "{out}\n{err}");
    assert!(out.contains("pi deferred-busy"));
    assert!(!out.contains("agy updated"), "{out}\n{err}");
    assert_eq!(
        fs::read_to_string(fixture.path_dir.join(".agy.version")).unwrap(),
        "1.1.0\n"
    );
    drop(busy);
    fixture.clear();
    let resumed = fixture.run(&[ac, "pi", "agy"], &[]);
    let (out, err) = text(&resumed);
    assert_eq!(resumed.status.code(), Some(0), "{out}\n{err}");
    assert!(out.contains("pi updated before=1.0.0 after=1.1.0"));
    assert!(!out.contains("agy updated"), "{out}\n{err}");
}

#[test]
fn ambiguous_personal_pi_defers_until_separate_install_is_confirmed() {
    let fixture = Fixture::new();
    let ac = fixture.ac.to_str().unwrap();
    let before = fs::canonicalize(&fixture.personal_path).unwrap();
    let missing = fixture.run(&[ac, "pi"], &[("AC_PERSONAL_PI", "")]);
    let (out, err) = text(&missing);
    assert_eq!(missing.status.code(), Some(75), "{out}\n{err}");
    assert!(out.contains("pi deferred-unclear"));
    assert!(out.contains("pi deferrals=1"));
    assert_eq!(fixture.release_dirs(), 0);
    assert_eq!(fs::canonicalize(&fixture.personal_path).unwrap(), before);

    let worker_pi = fixture.worker_bin.join("pi");
    let same = fixture.run(
        &[ac, "pi"],
        &[("AC_PERSONAL_PI", worker_pi.to_str().unwrap())],
    );
    let (out, err) = text(&same);
    assert_eq!(same.status.code(), Some(75), "{out}\n{err}");
    assert!(out.contains("pi deferred-unclear"));
    assert!(out.contains("pi deferrals=2"));
    assert_eq!(fixture.release_dirs(), 0);

    let standalone_bin = fixture.temp.path().join("standalone-bin/pi");
    fs::create_dir_all(standalone_bin.parent().unwrap()).unwrap();
    fake(&standalone_bin);
    let standalone = fixture.temp.path().join("standalone/pi");
    fs::create_dir_all(standalone.parent().unwrap()).unwrap();
    symlink(&standalone_bin, &standalone).unwrap();
    let unresolvable = fixture.run(
        &[ac, "pi"],
        &[("AC_PERSONAL_PI", standalone.to_str().unwrap())],
    );
    let (out, err) = text(&unresolvable);
    assert_eq!(unresolvable.status.code(), Some(75), "{out}\n{err}");
    assert!(out.contains("pi deferred-unclear"));
    assert_eq!(fixture.release_dirs(), 0);
    let checked = fixture.run(
        &["--check", ac, "pi"],
        &[("AC_PERSONAL_PI", standalone.to_str().unwrap())],
    );
    assert_eq!(checked.status.code(), Some(75));
    assert!(text(&checked).0.contains("pi deferred-unclear"));

    let resumed = fixture.run(&[ac, "pi"], &[]);
    let (out, err) = text(&resumed);
    assert_eq!(resumed.status.code(), Some(0), "{out}\n{err}");
    assert!(out.contains("pi updated before=1.0.0 after=1.1.0 worker=1.10.0"));
    assert_eq!(fixture.release_dirs(), 1);
}

#[test]
fn recognition_checks_continue_between_updates() {
    let fixture = Fixture::new();
    let ac = fixture.ac.to_str().unwrap();
    let first = fixture.run(&[ac, "pi", "agy"], &[]);
    assert_eq!(first.status.code(), Some(0));
    let second = fixture.run(&[ac, "pi", "agy"], &[("FAKE_UNRECOGNIZED", "agy")]);
    let (out, err) = text(&second);
    assert_eq!(second.status.code(), Some(1), "{out}\n{err}");
    assert!(out.contains("worker updates not due"));
    assert!(out.contains("agy recognized=false"));
    assert!(!out.contains("pi updated") && !out.contains("agy updated"));
    let third = fixture.run(&[ac, "pi", "agy"], &[]);
    let (out, err) = text(&third);
    assert_eq!(third.status.code(), Some(0), "{out}\n{err}");
    assert!(out.contains("agy up-to-date before=1.1.0 after=1.1.0"));
}
