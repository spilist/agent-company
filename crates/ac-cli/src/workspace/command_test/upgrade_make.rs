use super::*;
use std::{
    fs,
    os::unix::fs::{PermissionsExt, symlink},
};

fn executable(file: &Path, body: &str) {
    fs::write(file, format!("#!/bin/sh\nset -eu\n{body}\n")).unwrap();
    fs::set_permissions(file, fs::Permissions::from_mode(0o755)).unwrap();
}

fn fixture(root: &Path) -> Command {
    let repo = root.join("repo");
    for directory in [
        "web/node_modules",
        "vendor/overlord/web",
        "target/release",
        "bin",
        ".tools",
    ] {
        fs::create_dir_all(repo.join(directory)).unwrap();
    }
    fs::write(
        repo.join(".gitignore"),
        "bin/\ntarget/\n.tools/\nweb/node_modules/\n",
    )
    .unwrap();
    fs::write(
        repo.join("Makefile"),
        include_str!("../../../../../Makefile"),
    )
    .unwrap();
    fs::write(repo.join("tools.mk"), "NPM_VERSION := 12\n").unwrap();
    fs::write(repo.join("rust-toolchain.toml"), "").unwrap();
    fs::write(repo.join("lean-toolchain"), "").unwrap();
    fs::write(repo.join(".tools/upgrade-tools.mk"), "old").unwrap();
    fs::write(repo.join("web/package-lock.json"), "new").unwrap();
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
        "user.email=fixture@example.org",
        "commit",
        "-qm",
        "fixture",
    ]);
    executable(
        &repo.join("bin/submake"),
        r#"
echo "$*" >> "$AC_STORE/calls"
if [ "$*" = '-B bootstrap-tools' ]; then echo ready > .tools/ready; fi
"#,
    );
    executable(&repo.join("bin/cargo"), "test -f .tools/ready");
    executable(
        &repo.join("bin/npm"),
        r#"
test -f .tools/ready
while [ "$1" != --prefix ]; do shift; done
cd "$2"
test "$(cat package-lock.json)" = new
case "$3" in
    ci) test ! -e node_modules; mkdir node_modules; cp package-lock.json node_modules/installed ;;
    run) cmp package-lock.json node_modules/installed; test -f ../vendor/overlord/web/data ;;
    *) exit 9 ;;
esac
"#,
    );
    executable(
        &repo.join("target/release/ac"),
        r#"
mkdir -p "$3/runtime/current"
echo "$6" > "$3/runtime/current/revision"
case "$OUTCOME" in
    error) exit 7 ;;
    wrong) echo wrong > "$3/runtime/current/revision" ;;
esac
"#,
    );
    let mut command = Command::new("make");
    command
        .current_dir(&repo)
        .env("PATH", format!("{}/bin:/usr/bin:/bin", repo.display()))
        .env("AC_STORE", root.join("store"))
        .args(["MAKE_COMMAND=bin/submake", "upgrade"]);
    command
}

#[test]
fn refreshes_pins_and_stages_locked_web_without_replacing_worker_modules() {
    let w = Workspace::new();
    let root = w.directory.path();
    let mut make = fixture(root);
    let result = make.env("OUTCOME", "success").output().unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(fs::read_to_string(root.join("worker-link")).unwrap(), "old");
    assert_eq!(
        fs::read_to_string(w.store.join("calls")).unwrap(),
        "-B bootstrap-tools\nformal\ncontext-hook-build\n"
    );
    assert!(!root.join("repo/.tools/upgrade-stage").exists());
}

#[test]
fn failed_install_survives_restart_until_a_verified_upgrade() {
    let mut w = Workspace::new();
    let mut make = fixture(w.directory.path());
    let pending = |w: &Workspace| {
        w.show()["conditions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|row| row["subject"] == "Workspace upgrade" && row["level"] == "attention")
    };
    assert!(!pending(&w));
    for outcome in ["error", "wrong"] {
        let result = make.env("OUTCOME", outcome).output().unwrap();
        assert!(!result.status.success());
        assert!(!String::from_utf8_lossy(&result.stdout).contains("Installed "));
        assert!(pending(&w));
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
    let result = make.env("OUTCOME", "success").output().unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert!(String::from_utf8_lossy(&result.stdout).contains("Installed "));
    assert!(!pending(&w));
}

#[test]
fn a_worker_does_not_share_an_install_from_an_older_lock() {
    let w = Workspace::new();
    let root = w.directory.path();
    let _make = fixture(root);
    let repo = root.join("repo");
    let primary = root.join("primary");
    fs::create_dir_all(primary.join("web/node_modules/.bin")).unwrap();
    fs::write(primary.join("web/package-lock.json"), "new").unwrap();
    fs::write(primary.join("web/node_modules/.ac-lock"), "old").unwrap();
    executable(&repo.join("bin/git"), "echo \"$AC_STORE/../primary/.git\"");
    let mut share = Command::new("make");
    share
        .current_dir(&repo)
        .env("PATH", format!("{}/bin:/usr/bin:/bin", repo.display()))
        .env("AC_STORE", &w.store)
        .args(["MAKE_COMMAND=bin/submake", "web-share"]);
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
    fs::create_dir_all(repo.join("web/node_modules/.bin")).unwrap();
    for dir in [primary, repo] {
        fs::write(dir.join("web/node_modules/.ac-lock"), "new").unwrap();
    }
    assert!(share.output().unwrap().status.success());
    assert_eq!(
        fs::read_to_string(w.store.join("calls")).unwrap(),
        "web-bootstrap\n"
    );
}
