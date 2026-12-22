use super::*;
use std::{fs, os::unix::fs::symlink};

const XTASK: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../target/xtask/debug/xtask"
);

pub(crate) fn fixture(root: &Path) -> Command {
    let repo = root.join("repo");
    for directory in [
        "web/node_modules",
        "vendor/overlord/web",
        "target/release",
        "bin/pinned",
        "tools",
        ".tools",
    ] {
        fs::create_dir_all(repo.join(directory)).unwrap();
    }
    fs::write(
        repo.join(".gitignore"),
        "bin/\ntarget/\n.tools/\nweb/node_modules/\n",
    )
    .unwrap();
    installer(&repo);
    fs::write(repo.join("web/package-lock.json"), "new").unwrap();
    fs::write(repo.join("web/package.json"), "new manifest").unwrap();
    fs::write(repo.join("vendor/overlord/web/data"), "data").unwrap();
    fs::write(repo.join("web/node_modules/linked"), "old").unwrap();
    symlink(
        repo.join("web/node_modules/linked"),
        root.join("worker-link"),
    )
    .unwrap();
    let git = |args: &[&str]| {
        assert!(
            Command::new("git")
                .current_dir(&repo)
                .args(args)
                .status()
                .unwrap()
                .success()
        );
    };
    git(&["init", "-q"]);
    git(&["add", "."]);
    git(&[
        "-c",
        "user.name=Fixture",
        "-c",
        "user.email=fixture@localhost",
        "commit",
        "-qm",
        "fixture",
    ]);
    for path in [
        "bin/cargo",
        "bin/npm",
        "bin/pinned/npm",
        "target/release/ac",
    ] {
        fixture_link(&repo.join(path));
    }
    let mut command = Command::new(repo.join("install.sh"));
    command
        .current_dir(&repo)
        .env("PATH", format!("{}/bin:/usr/bin:/bin", repo.display()))
        .env("AC_STORE", root.join("store"))
        .env("XTASK", XTASK);
    command
}

#[test]
fn refreshes_pins_and_stages_locked_web_without_replacing_worker_modules() {
    let w = Workspace::new();
    let root = w.directory.path();
    let mut install = fixture(root);
    let result = install.env("OUTCOME", "success").output().unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(fs::read_to_string(root.join("worker-link")).unwrap(), "old");
    assert_eq!(
        fs::read_to_string(w.store.join("calls")).unwrap(),
        "bootstrap-tools\nformal\ncontext-hook-build\n"
    );
    assert_eq!(
        fs::read_to_string(w.store.join("npm-resolutions")).unwrap(),
        "npm\n"
    );
    assert!(!root.join("repo/.tools/upgrade-stage").exists());
}

#[test]
fn a_descendant_holding_the_output_pipe_does_not_hold_the_upgrade() {
    let w = Workspace::new();
    let mut install = fixture(w.directory.path());
    let marker = w.directory.path().join("linger");
    let id = "d".repeat(32);
    install.env("LINGER", &marker).env("INVOCATION_ID", &id);
    for outcome in ["context-hook-build", "success"] {
        let started = std::time::Instant::now();
        let result = install.env("OUTCOME", outcome).output().unwrap();
        assert!(started.elapsed().as_secs() < 45, "{outcome} waited");
        assert_eq!(result.status.success(), outcome == "success", "{outcome}");
    }
    let summary = w
        .store
        .join(format!("runtime/landing-install-summary-{id}"));
    assert_eq!(
        fs::read_to_string(summary).unwrap(),
        "cargo xtask context-hook-build\t1\tother\n"
    );
    for pid in fs::read_to_string(marker).unwrap().lines() {
        assert!(
            Command::new("kill").arg(pid).status().unwrap().success(),
            "the child did not outlive its command"
        );
    }
}

#[test]
fn a_second_upgrade_stops_before_the_stage_while_one_runs() {
    let w = Workspace::new();
    let mut install = fixture(w.directory.path());
    fs::create_dir_all(w.store.join("runtime")).unwrap();
    let running = fs::File::create(w.store.join("runtime/upgrade.lock")).unwrap();
    rustix::fs::flock(
        &running,
        rustix::fs::FlockOperation::NonBlockingLockExclusive,
    )
    .unwrap();
    let pending = w.store.join("runtime/upgrade-pending");
    fs::write(&pending, "2026-12-21T02:38:00Z running-upgrade\n").unwrap();
    let refused = install.env("OUTCOME", "success").output().unwrap();
    assert!(!refused.status.success());
    assert!(String::from_utf8_lossy(&refused.stderr).contains("Another upgrade is running"));
    assert!(!w.store.join("calls").exists());
    assert_eq!(
        fs::read_to_string(&pending).unwrap(),
        "2026-12-21T02:38:00Z running-upgrade\n"
    );
    drop(running);
    let result = install.output().unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
}

#[test]
fn failed_install_survives_restart_until_a_verified_upgrade() {
    let mut w = Workspace::new();
    let mut install = fixture(w.directory.path());
    let pending = |w: &Workspace| {
        w.show()["conditions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|row| row["subject"] == "Workspace upgrade" && row["level"] == "attention")
    };
    assert!(!pending(&w));
    let revision = w.store.join("runtime/current/revision");
    fs::create_dir_all(revision.parent().unwrap()).unwrap();
    fs::write(&revision, "previous").unwrap();
    for outcome in [
        "compiler",
        "npm-version",
        "dependency",
        "formal",
        "release",
        "assets",
        "revision",
        "error",
        "wrong",
    ] {
        if outcome == "revision" {
            install.env(
                "AC_UPGRADE_REVISION",
                "0000000000000000000000000000000000000000",
            );
        } else {
            install.env_remove("AC_UPGRADE_REVISION");
        }
        let id = "a".repeat(32);
        if matches!(outcome, "dependency" | "release") {
            install.env("INVOCATION_ID", &id);
        } else {
            install.env_remove("INVOCATION_ID");
        }
        let result = install.env("OUTCOME", outcome).output().unwrap();
        if let Some(summary) = match outcome {
            "dependency" => Some("npm ci --ignore-scripts\t1\tother\n"),
            "release" => Some("cargo build\t1\tmissing\n"),
            _ => None,
        } {
            let runtime = w.store.join("runtime");
            assert_eq!(
                fs::read_to_string(runtime.join(format!("landing-install-summary-{id}"))).unwrap(),
                summary
            );
            assert!(
                fs::read_to_string(runtime.join(format!("landing-install-diagnostic-{id}")))
                    .unwrap()
                    .contains("SYNTHETIC")
            );
            fs::remove_file(runtime.join(format!("landing-install-summary-{id}"))).unwrap();
            fs::remove_file(runtime.join(format!("landing-install-diagnostic-{id}"))).unwrap();
        }
        assert!(!result.status.success());
        assert!(!String::from_utf8_lossy(&result.stdout).contains("Installed "));
        assert!(pending(&w));
        assert_eq!(
            fs::read_to_string(&revision).unwrap() != "previous",
            matches!(outcome, "error" | "wrong"),
            "{outcome}"
        );
        assert_eq!(
            fs::read_to_string(w.directory.path().join("worker-link")).unwrap(),
            "old"
        );
        if outcome == "compiler" {
            w.stop();
            w.start();
            assert!(pending(&w));
        }
        assert!(
            !w.directory
                .path()
                .join("repo/.tools/upgrade-stage")
                .exists()
        );
    }
    w.stop();
    w.start();
    assert!(pending(&w));
    let result = install.env("OUTCOME", "success").output().unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert!(String::from_utf8_lossy(&result.stdout).contains("Installed "));
    assert!(!pending(&w));
    let first = fs::read_to_string(&revision).unwrap();
    let repo = w.directory.path().join("repo");
    assert!(
        Command::new("git")
            .current_dir(&repo)
            .args([
                "-c",
                "user.name=Fixture",
                "-c",
                "user.email=fixture@localhost",
                "commit",
                "--allow-empty",
                "-qm",
                "next"
            ])
            .status()
            .unwrap()
            .success()
    );
    assert!(install.output().unwrap().status.success());
    let next = Command::new("git")
        .current_dir(&repo)
        .args(["rev-parse", "HEAD"])
        .output()
        .unwrap();
    let installed = fs::read_to_string(&revision).unwrap();
    assert_ne!(installed, first);
    assert_eq!(installed, String::from_utf8(next.stdout).unwrap().trim());
    assert!(!pending(&w));
}

#[test]
fn a_worker_shares_only_an_install_matching_the_lock_and_manifest() {
    let w = Workspace::new();
    let root = w.directory.path();
    let _install = fixture(root);
    let repo = root.join("repo");
    let primary = root.join("primary");
    fs::create_dir_all(primary.join("web/node_modules/.bin")).unwrap();
    fs::write(primary.join("web/package-lock.json"), "new").unwrap();
    fs::write(primary.join("web/package.json"), "new manifest").unwrap();
    let receipts = primary.join("web/node_modules");
    fs::write(receipts.join(".ac-lock"), "old").unwrap();
    fs::write(receipts.join(".ac-manifest"), "old manifest").unwrap();
    fixture_link(&repo.join("bin/git"));
    let mut share = Command::new(XTASK);
    share
        .current_dir(&repo)
        .env("PATH", format!("{}/bin:/usr/bin:/bin", repo.display()))
        .env("AC_STORE", &w.store)
        .arg("web-share");
    let result = share.output().unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(
        fs::read_to_string(w.store.join("calls")).unwrap(),
        "web-bootstrap\n"
    );
    assert_eq!(
        fs::read_to_string(primary.join("web/node_modules/.ac-lock")).unwrap(),
        "old"
    );
    fs::write(receipts.join(".ac-lock"), "new").unwrap();
    assert!(share.output().unwrap().status.success());
    assert!(!repo.join("web/node_modules/.bin").is_symlink());
    assert_eq!(
        fs::read_to_string(receipts.join(".ac-manifest")).unwrap(),
        "old manifest"
    );
    fs::write(receipts.join(".ac-manifest"), "new manifest").unwrap();
    fs::create_dir(primary.join("web/node_modules/$app")).unwrap();
    assert!(share.output().unwrap().status.success());
    let bin = repo.join("web/node_modules/.bin");
    assert_eq!(
        fs::read_link(&bin).unwrap(),
        primary.join("web/node_modules/.bin")
    );
    assert!(!repo.join("web/node_modules/$app").exists());
    fs::remove_file(&bin).unwrap();
    fs::create_dir_all(bin).unwrap();
    let local = repo.join("web/node_modules/.ac-manifest");
    fs::write(&local, "old manifest").unwrap();
    assert!(share.output().unwrap().status.success());
    assert_eq!(fs::read_to_string(&local).unwrap(), "new manifest");
    assert!(share.output().unwrap().status.success());
    assert_eq!(
        fs::read_to_string(w.store.join("calls")).unwrap(),
        "web-bootstrap\nweb-bootstrap\nweb-bootstrap\n"
    );
}
