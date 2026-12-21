#![cfg(target_os = "linux")]
use super::Workspace;
use serde_json::{Value, json};
use std::{
    fs,
    os::unix::{fs::PermissionsExt, process::CommandExt},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
};

/// A process that is not any turn's, or a live member's process group.
struct Running(Child);

impl Running {
    fn in_(cwd: &Path) -> Self {
        Self(
            Command::new("sleep")
                .arg("120")
                .current_dir(cwd)
                .stdin(Stdio::null())
                .process_group(0)
                .spawn()
                .unwrap(),
        )
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

struct Machine {
    root: PathBuf,
    boot: String,
}

impl Machine {
    fn ac(&self, args: &[&str]) -> Value {
        let out = Command::new(env!("CARGO_BIN_EXE_ac"))
            .args(args)
            .env("AC_SLOTS", self.root.join("slots"))
            .env("AC_SLOT_COUNT", "3")
            .env("PATH", format!("{}/bin:/usr/bin:/bin", self.root.display()))
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        serde_json::from_slice(&out.stdout).unwrap()
    }

    /// A cron slot whose wake started later than every process now running.
    fn claim(&self) -> (PathBuf, String, String) {
        let owner = format!("cron2-{}:999999999999:claude", self.boot);
        let repo = self.root.join("project");
        let claim = self.ac(&["slot", "claim", repo.to_str().unwrap(), &owner]);
        (
            PathBuf::from(claim["tree"].as_str().unwrap()),
            claim["token"].as_str().unwrap().to_owned(),
            owner,
        )
    }

    fn wake(&self, w: &Workspace) -> Value {
        self.ac(&[
            "worker",
            "cron",
            self.root.join("state").to_str().unwrap(),
            &w.endpoint,
            w.credential("worker-a").to_str().unwrap(),
            self.root.join("project").to_str().unwrap(),
            "claude",
        ])
    }

    fn cli(&self, script: &str) {
        let path = self.root.join("bin/claude");
        fs::write(&path, format!("#!/bin/sh\n{script}\n")).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    }
}

#[test]
fn the_next_wake_takes_over_a_cut_off_task_beside_a_live_member() {
    let w = Workspace::new();
    w.open();
    w.apply("second", "commander", json!({"operation":"open","title":"Held task","body":"A member is on it","requirements":"The member keeps it","session":"worker-a","consumer":"commander"}));
    for (key, task) in [("held", "ws-request-task"), ("orphan", "ws-second-task")] {
        let show = w.show();
        let thread = show["threads"]
            .as_array()
            .unwrap()
            .iter()
            .find(|t| t["id"] == task)
            .unwrap();
        w.apply(
            key,
            "worker-a",
            json!({"operation":"take","task":task,"expected":thread["basis"]["task"]["expected"]}),
        );
    }
    let root = w.directory.path().to_path_buf();
    let machine = Machine {
        boot: fs::read_to_string("/proc/sys/kernel/random/boot_id")
            .unwrap()
            .trim()
            .to_owned(),
        root: root.clone(),
    };
    let repo = root.join("project");
    fs::create_dir_all(root.join("bin")).unwrap();
    fs::create_dir(&repo).unwrap();
    for args in [
        &["init", "-q"][..],
        &[
            "-c",
            "user.name=T",
            "-c",
            "user.email=fixture",
            "commit",
            "-q",
            "--allow-empty",
            "-m",
            "init",
        ],
    ] {
        assert!(
            Command::new("git")
                .arg("-C")
                .arg(&repo)
                .args(args)
                .status()
                .unwrap()
                .success()
        );
    }

    // Slot 1: a dead turn's request scratch, and a process that was there before the claim.
    fs::create_dir_all(root.join("slots")).unwrap();
    let (dead, _, _) = machine.claim();
    fs::create_dir(dead.join(".worker")).unwrap();
    fs::write(dead.join(".worker/task.json"), "{}").unwrap();
    let _earlier = Running::in_(&dead);
    // Slot 2: a live member that was handed the second task.
    let (tree, token, owner) = machine.claim();
    let member = Running::in_(&tree);
    let slot = tree.parent().unwrap();
    fs::write(slot.join("cron-wake.group"), member.0.id().to_string()).unwrap();
    fs::write(
        slot.join("cron-wake.json"),
        json!({"token":token,"owner":owner,"boot":machine.boot,"start":999999999999u64,
            "phase":"starting","handed":"ws-request-task","before":["ws-held","ws-orphan"]})
        .to_string(),
    )
    .unwrap();

    let prompt = root.join("prompt");
    let record = root.join("record");
    let ack = root.join("ack.json");
    let view = w.show();
    let request = view["comments"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["thread"] == "ws-second-task")
        .unwrap();
    fs::write(
        &ack,
        json!({"key":"turn-read","command":{"operation":"acknowledge","thread":"ws-second-task",
            "comment":request["id"],"digest":request["source"]["snapshot"]}})
        .to_string(),
    )
    .unwrap();
    machine.cli(&format!(
        "for a; do printf '%s' \"$a\"; done > {prompt}\n{ac} workspace apply {endpoint} {key} {ack} >/dev/null || exit 9\ncat \"$AC_CRON_TASKS\" > {record}\necho '{limit}'\nexit 1",
        prompt = prompt.display(),
        ac = env!("CARGO_BIN_EXE_ac"),
        endpoint = w.endpoint,
        key = w.credential("worker-a").display(),
        ack = ack.display(),
        record = record.display(),
        limit = json!({"type":"rate_limit_event","rate_limit_info":{"status":"rejected","resetsAt":u32::MAX}}),
    ));

    let woke = machine.wake(&w);
    assert_eq!(woke["act"], "ran", "{woke}");
    assert_eq!(woke["ended"]["exit"], 1, "{woke}");
    let said = fs::read_to_string(&prompt).unwrap();
    assert!(
        said.contains(
            "continue the stopped task ws-second-task with its existing sortie ws-orphan"
        ),
        "{said}"
    );
    assert!(!said.contains("ws-request-task"), "{said}");
    assert!(said.contains("worker-a@ws-second-task"), "{said}");
    assert_eq!(fs::read_to_string(&record).unwrap(), "-\n");
    let slots = machine.ac(&["slot", "list"]);
    assert!(slots["slots"][0]["owner"].is_null(), "{slots}");
    assert_eq!(slots["slots"][1]["owner"], owner.as_str(), "{slots}");

    // The CLI refused for its limit, so the next wake does not start it again.
    assert_eq!(woke["limited_until"], u32::MAX, "{woke}");
    let skipped = machine.wake(&w);
    assert_eq!(skipped["act"], "no_cli", "{skipped}");
}
