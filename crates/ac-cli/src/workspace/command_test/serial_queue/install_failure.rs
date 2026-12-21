//! 2026-12-21: an installer unit failed and the queue logged `status:unknown` for 45 minutes.
//! The manual install that had already succeeded did not release it either.
use super::{Workspace, wait};
use crate::upgrade_test::fixture_link;
use std::{fs, path::Path};

/// Make the next launched upgrade fail like the incident did.
pub(super) fn arm(w: &Workspace, root: &Path) {
    fs::write(w.store.join("fail-upgrade"), "").unwrap();
    fs::write(
        root.join("journalctl.out"),
        "No such file or directory (os error 2)\n./install.sh failed; inspect the install and its backup before retrying\n",
    )
    .unwrap();
    if !root.join("journalctl").exists() {
        fixture_link(&root.join("journalctl"));
    }
    fs::write(root.join("journalctl.fixture"), "unit-replay-journalctl").unwrap();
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

/// Failure is named once and rerun twice, then held with a second notice; a manual install of
/// the same merge, and nothing else, lets the queue finish this report and take the next.
pub(super) fn recover(w: &Workspace, root: &Path, task: &str, merged: &str) {
    let log = || fs::read_to_string(root.join("server.stderr")).unwrap();
    wait(root, "the launched upgrade fails", || {
        fs::read_to_string(w.store.join("upgrade-failed")).is_ok_and(|rev| rev == merged)
    });
    let pending = w.store.join("runtime/upgrade-pending");
    assert!(pending.exists());
    unit(root, 'a');
    fs::write(root.join("unit-status.fixture"), "unit-replay-unit-status").unwrap();
    wait(root, "first rerun", || restarts(root) >= 1);
    wait(root, "first rerun logged", || {
        log().contains("No such file or directory (os error 2)") && log().contains("Rerun 1/2")
    });
    wait(root, "failure notice", || {
        notices(w, task, "failed").len() == 1
    });
    let first = notices(w, task, "failed").remove(0);
    assert!(
        first.contains(merged) && first.contains("No such file or directory (os error 2)"),
        "{first}"
    );
    unit(root, 'b');
    wait(root, "second rerun", || restarts(root) >= 2);
    unit(root, 'c');
    wait(root, "held after the last rerun", || {
        notices(w, task, "held").len() == 1
    });
    assert!(log().contains("failed after 2 reruns"));
    let reruns = restarts(root);
    assert_eq!(reruns, 2);
    assert_eq!(notices(w, task, "failed").len(), 1);
    // The hold stays while the failure stands: more passes neither rerun nor notify again.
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
    // Main installs the same merge by hand, as docs/Landing.md describes.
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
