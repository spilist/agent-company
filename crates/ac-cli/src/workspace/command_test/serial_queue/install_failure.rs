use super::{Workspace, wait};
use crate::upgrade_test::upgrade_build;
use serde_json::json;
use std::{fs, os::unix::fs::PermissionsExt, path::Path};

pub(super) fn arm(w: &Workspace) {
    fs::write(w.store.join("fail-upgrade"), "").unwrap();
}

fn unit(root: &Path, invocation: char) {
    fs::write(
        root.join("unit-status.out"),
        format!(
            "LoadState=loaded\nActiveState=failed\nSubState=failed\nResult=exit-code\nExecMainStatus=2\nInvocationID={}\n",
            invocation.to_string().repeat(32)
        ),
    )
    .unwrap();
}

fn notices(w: &Workspace, task: &str, kind: &str) -> Vec<String> {
    w.show()["comments"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| {
            c["thread"] == task
                && c["id"]
                    .as_str()
                    .unwrap()
                    .starts_with(&format!("install-{kind}-"))
        })
        .map(|c| c["body"].as_str().unwrap().to_owned())
        .collect()
}

fn observations(root: &Path) -> usize {
    fs::read_to_string(root.join("unit-status.args"))
        .unwrap_or_default()
        .lines()
        .filter(|line| line.contains(" show "))
        .count()
}

fn restarts(root: &Path) -> usize {
    fs::read_to_string(root.join("unit-status.args"))
        .unwrap_or_default()
        .lines()
        .filter(|line| line.contains("--no-block start ac-landing-"))
        .count()
}

fn real_failures(w: &Workspace) {
    let checkout = tempfile::tempdir().unwrap();
    let mut install = upgrade_build::fixture(checkout.path());
    install.env("AC_STORE", &w.store);
    let armed = w.store.join("fail-upgrade");
    fs::remove_file(&armed).unwrap();
    let locked = checkout.path().join("repo/.tools/upgrade-stage/locked");
    fs::create_dir_all(&locked).unwrap();
    fs::write(locked.join("file"), "").unwrap();
    let mode = |mode| fs::set_permissions(&locked, fs::Permissions::from_mode(mode)).unwrap();
    mode(0o500);
    for (id, outcome) in [("a", "success"), ("c", "release")] {
        let result = install
            .env("INVOCATION_ID", id.repeat(32))
            .env("OUTCOME", outcome)
            .output()
            .unwrap();
        assert!(!result.status.success(), "{outcome}");
        if id == "a" {
            mode(0o700);
        }
    }
    arm(w);
}

pub(super) fn recover(w: &Workspace, root: &Path, task: &str, merged: &str) {
    let log = || fs::read_to_string(root.join("server.stderr")).unwrap();
    wait(root, "the launched upgrade fails", || {
        fs::read_to_string(w.store.join("upgrade-failed")).is_ok_and(|rev| rev == merged)
    });
    let pending = w.store.join("runtime/upgrade-pending");
    assert!(pending.exists());
    w.reject("cancel-during-install", "commander", json!({"operation":"cancel","task":task,"expected":w.basis_for(task),"reason":"Fixture cancellation"}));
    w.reject("revoke-main-during-install", "commander", json!({"operation":"revoke_commission","commission":"builtin-commission","reason":"Fixture revocation"}));
    real_failures(w);
    unit(root, 'a');
    fs::write(root.join("unit-status.fixture"), "unit-replay-unit-status").unwrap();
    wait(root, "first rerun", || restarts(root) >= 1);
    wait(root, "first rerun logged", || {
        log().contains("clear upgrade stage (exit status unavailable, permission was denied)")
            && log().contains("Rerun 1/2")
    });
    wait(root, "failure notice", || {
        notices(w, task, "failed").len() == 1
    });
    let first = notices(w, task, "failed").remove(0);
    assert!(
        first.contains(merged)
            && first
                .contains("clear upgrade stage (exit status unavailable, permission was denied)"),
        "{first}"
    );
    unit(root, 'b');
    wait(root, "second rerun", || restarts(root) >= 2);
    unit(root, 'c');
    wait(root, "held after the last rerun", || {
        notices(w, task, "held").len() == 1
    });
    wait(root, "hold logged", || {
        log().contains("failed after 2 reruns")
    });
    let held = notices(w, task, "held").remove(0);
    assert!(held.contains("the reserved checkout"));
    assert!(held.contains("cargo build (exit status 1, a file or directory was missing)"));
    for (body, id) in [(first, "a"), (held, "c")] {
        assert!(body.contains(&format!(
            "journalctl --user _SYSTEMD_INVOCATION_ID={}",
            id.repeat(32)
        )));
        assert!(!body.contains("SYNTHETIC") && !body.contains(root.to_str().unwrap()));
        assert!(
            !body.contains("upgrade-stage") && !body.contains("/tmp"),
            "{body}"
        );
    }
    let reruns = restarts(root);
    assert_eq!(reruns, 2);
    assert_eq!(notices(w, task, "failed").len(), 1);
    let seen = observations(root);
    wait(root, "held across passes", || {
        observations(root) >= seen + 2
    });
    assert_eq!(restarts(root), reruns);
    assert_eq!(
        (
            notices(w, task, "failed").len(),
            notices(w, task, "held").len()
        ),
        (1, 1)
    );
    fs::remove_file(w.store.join("fail-upgrade")).unwrap();
    fs::create_dir_all(w.store.join("runtime/current")).unwrap();
    fs::write(w.store.join("runtime/current/revision"), merged).unwrap();
    fs::remove_file(&pending).unwrap();
    wait(root, "manual install confirmed", || {
        !fs::exists(w.store.join("landing-install.json")).unwrap()
    });
    assert_eq!(restarts(root), reruns);
    for file in ["unit-status.fixture", "unit-status.out", "unit-status.args"] {
        fs::remove_file(root.join(file)).unwrap();
    }
}
