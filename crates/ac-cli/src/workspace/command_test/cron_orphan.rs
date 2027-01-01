#![cfg(target_os = "linux")]
use crate::{
    conversation::{Workspace, found},
    delivery::worker_helpers::age_take,
    fixture::git,
    overlord::Overlord,
    success,
};
use serde_json::{Value, json};
use std::{
    fs,
    os::unix::process::CommandExt,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
};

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
    stand: Overlord,
}

impl Machine {
    fn claim(&self) -> (PathBuf, String, String) {
        let owner = format!("cron2-{}:999999999999:claude", self.boot);
        let repo = self.root.join("project");
        let claim = self.slot(&["claim", repo.to_str().unwrap(), &owner]);
        (
            PathBuf::from(claim["tree"].as_str().unwrap()),
            claim["token"].as_str().unwrap().to_owned(),
            owner,
        )
    }

    fn wake_command(&self, w: &Workspace, clis: &str) -> Command {
        let mut command = w.wake_command(
            &self.stand,
            &w.endpoint,
            &self.root.join("state"),
            "worker-a",
            &self.root.join("project"),
            clis,
            &self.root.join("bin"),
        );
        command.env("AC_SLOT_COUNT", "3");
        command
    }

    fn wake(&self, w: &Workspace) -> Value {
        success(self.wake_command(w, "claude").output().unwrap())
    }

    fn slot(&self, args: &[&str]) -> Value {
        let output = Command::new(env!("CARGO_BIN_EXE_ac"))
            .arg("slot")
            .args(args)
            .env("AC_SLOTS", self.root.join("slots"))
            .env_remove("AC_CRON_OWNER")
            .env_remove("AC_CRON_TASKS")
            .env_remove("AC_CRON_MEMBER")
            .env_remove("AC_OVERLORD")
            .env("AC_WORKER_LOADAVG_FILE", "/nonexistent")
            .env("HOME", "/nonexistent")
            .env("AC_SLOT_COUNT", "3")
            .env("PATH", format!("{}/bin:/usr/bin:/bin", self.root.display()))
            .output()
            .unwrap();
        success(output)
    }
}

fn switch(w: &Workspace, version: u64, enabled: bool, skip: &[&str]) {
    w.apply(
        &format!("switch-{version}"),
        "commander",
        json!({"operation":"seat_loop","enabled":enabled,"skip":skip,"reason":"Fixture","expected":version}),
    );
}

#[cfg(target_os = "linux")]
#[test]
fn a_turn_and_all_it_starts_run_with_no_new_privs() {
    let directory = tempfile::tempdir().unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_ac"))
        .args(["worker", "cron-supervise"])
        .arg(directory.path().join("group"))
        .args(["grep", "^NoNewPrivs:", "/proc/self/status"])
        .output()
        .unwrap();
    assert!(out.status.success());
    assert_eq!(String::from_utf8_lossy(&out.stdout), "NoNewPrivs:\t1\n");
}

#[test]
fn the_next_wake_takes_over_a_cut_off_task_beside_a_live_member() {
    let w = Workspace::new();
    crate::seat_loop::enable(&w);
    w.open();
    w.apply("second", "commander", json!({"operation":"open","title":"Held task","body":"A member is on it","requirements":"The member keeps it","session":"worker-a","consumer":"commander"}));
    for (key, task) in [("held", "ws-request-task"), ("orphan", "ws-second-task")] {
        w.apply(
            key,
            "worker-a",
            json!({"operation":"take","task":task,"expected":w.basis_for(task)}),
        );
    }
    let root = w.directory.path().to_path_buf();
    let stand = Overlord::start(&w, vec![]);
    let machine = Machine {
        boot: fs::read_to_string("/proc/sys/kernel/random/boot_id")
            .unwrap()
            .trim()
            .to_owned(),
        root: root.clone(),
        stand,
    };
    let repo = root.join("project");
    fs::create_dir_all(root.join("bin")).unwrap();
    fs::create_dir(&repo).unwrap();
    fs::write(repo.join(".gitignore"), "seen\nseen.env\ngo\n").unwrap();
    git(&repo, &["init", "-q"]);
    git(&repo, &["add", ".gitignore"]);
    git(&repo, &["commit", "-q", "-m", "init"]);

    fs::create_dir_all(root.join("slots")).unwrap();
    let (dead, _, _) = machine.claim();
    fs::create_dir(dead.join(".worker")).unwrap();
    fs::write(dead.join(".worker/task.json"), "{}").unwrap();
    let _earlier = Running::in_(&dead);
    let (tree, token, owner) = machine.claim();
    let member = Running::in_(&tree);
    let slot = tree.parent().unwrap();
    fs::write(slot.join("cron-wake.group"), member.0.id().to_string()).unwrap();
    fs::write(
        slot.join("cron-wake.json"),
        json!({"token":token,"owner":owner,"boot":machine.boot,"start":999999999999u64,
            "phase":"starting","handed":"ws-request-task","sortie":"ws-held",
            "actor":"worker-a","before":[]})
        .to_string(),
    )
    .unwrap();
    git(
        &tree,
        &["switch", "-q", "-c", "worker/worker-a@ws-request-task"],
    );
    age_take(&w, "ws-request-task");
    let cli = root.join("bin/claude");
    crate::fixture::executable::script(&cli, crate::delivery::worker::AGENT);

    let early = machine.wake(&w);
    assert_eq!(early["act"], "idle", "{early}");
    w.apply("third", "commander", json!({"operation":"open","title":"Ready task","body":"A member takes it","requirements":"The member keeps it","session":"worker-a","consumer":"commander"}));
    age_take(&w, "ws-second-task");
    let turn = machine
        .wake_command(&w, "claude")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let started = root.join("slots/1/tree/seen.env");
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
    while !started.exists() {
        assert!(std::time::Instant::now() < deadline, "the turn never began");
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    std::thread::sleep(std::time::Duration::from_millis(200));
    let said = fs::read_to_string(root.join("slots/1/tree/seen")).unwrap();
    assert!(
        said.contains("work on task ws-second-task with its existing sortie ws-orphan"),
        "{said}"
    );
    assert!(!said.contains("ws-request-task"), "{said}");
    assert!(said.contains("worker-a@ws-second-task"), "{said}");
    let environment = fs::read_to_string(&started).unwrap();
    assert!(
        ["AC_CRON_OWNER", "GIT_AUTHOR_EMAIL", "GIT_COMMITTER_NAME"]
            .iter()
            .all(|expected| environment.lines().any(|name| name == *expected)),
        "{environment}"
    );

    let take =
        json!({"operation":"take","task":"ws-third-task","expected":w.basis_for("ws-third-task")});
    let marker: Value =
        serde_json::from_slice(&fs::read(root.join("slots/1/cron-wake.json")).unwrap()).unwrap();
    let turn_owner = marker["owner"].as_str().unwrap();
    let applied = w
        .command("turn-take", "worker-a", take)
        .env("AC_CRON_OWNER", turn_owner)
        .output()
        .unwrap();
    let receipt = success(applied);
    let taken = w.show();
    let third = found(&taken["journal"], "tasks", "id", "ws-third-task");
    let current = third["current_sortie"].as_str().unwrap();
    assert_eq!(receipt["result"]["key"], current);
    assert!(current.starts_with("ws-c"), "{current}");
    age_take(&w, "ws-third-task");
    let beside = machine.wake(&w);
    assert_eq!(beside["act"], "idle", "{beside}");
    switch(&w, 1, false, &[]);
    let off = machine.wake(&w);
    assert_eq!((&off["act"], &off["live"]), (&json!("off"), &json!(2)));

    let log = fs::read_dir(root.join("state"))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .find(|path| path.extension().is_some_and(|ext| ext == "log"))
        .unwrap();
    let refused = json!({"type":"rate_limit_event","rate_limit_info":{"status":"rejected","resetsAt":u32::MAX}});
    fs::write(&log, format!("{refused}\n")).unwrap();
    fs::write(root.join("slots/1/tree/go"), "").unwrap();
    let woke = success(turn.wait_with_output().unwrap());
    assert_eq!(woke["act"], "ran", "{woke}");
    assert_eq!(woke["ended"]["exit"], 7, "{woke}");
    assert_eq!(woke["released"], true, "{woke}");
    let slots = machine.slot(&["list"]);
    assert!(slots["slots"][0]["owner"].is_null(), "{slots}");
    assert_eq!(slots["slots"][1]["owner"], owner.as_str(), "{slots}");

    assert_eq!(machine.wake(&w)["act"], "off", "stopped work waits too");
    switch(&w, 2, true, &["claude@host-a"]);
    let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let closed = format!("http://{}", port.local_addr().unwrap());
    drop(port);
    let output = machine
        .wake_command(&w, "claude")
        .env("AC_OVERLORD", closed)
        .output()
        .unwrap();
    let unreadable: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(unreadable["act"], "unreadable", "{unreadable}");
    assert!(unreadable["reason"].as_str().unwrap().contains("own name"));
    switch(&w, 3, true, &[]);
    let load = root.join("loadavg");
    fs::write(&load, "9999.00 9999.00 9999.00 1/1 1").unwrap();
    let mut loaded = machine.wake_command(&w, "claude");
    let loaded = loaded.env("AC_WORKER_LOADAVG_FILE", load).output().unwrap();
    let loaded: Value = serde_json::from_slice(&loaded.stdout).unwrap();
    assert_eq!(loaded["act"], "overloaded", "{loaded}");
    let turns = fs::read_dir(root.join("state")).unwrap();
    let turns = turns.filter(|e| e.as_ref().unwrap().path().extension().is_some());
    assert_eq!(turns.count(), 1, "no refused wake starts a turn");
    let now = std::time::UNIX_EPOCH.elapsed().unwrap().as_secs();
    let again = woke["limited_until"].as_u64().unwrap();
    assert!(now < again && again <= now + 3600, "{woke}");
    let skipped = machine.wake(&w);
    assert_eq!(skipped["act"], "no_cli", "{skipped}");
    fs::write(repo.join("go"), "").unwrap();
    git(&repo, &["add", "-f", "go"]);
    git(
        &repo,
        &["commit", "-q", "-m", "Finish the fallback immediately"],
    );
    crate::fixture::executable::script(root.join("bin/codex"), crate::delivery::worker::AGENT);
    fs::write(root.join("state/cron-cursor"), "0").unwrap();
    let fallback = success(machine.wake_command(&w, "claude,codex").output().unwrap());
    assert_eq!(fallback["ended"]["exit"], 7, "{fallback}");
    assert_eq!(
        (&fallback["act"], &fallback["cli"]),
        (&json!("ran"), &json!("codex")),
        "{fallback}"
    );
}
