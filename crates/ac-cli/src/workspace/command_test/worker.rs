use super::{Overlord, Workspace, pane, until};
use crate::success;
use serde_json::{Value, json};
use std::{os::unix::fs::PermissionsExt, path::Path, process::Command};

const TASK: &str = "ws-request-task";

fn git(project: &Path, args: &[&str]) {
    let identity = ["-c", "user.name=F", "-c", "user.email=f@example.test"];
    let mut git = Command::new("git");
    git.arg("-C").arg(project).args(identity).args(args);
    assert!(git.status().unwrap().success());
}

fn worker(w: &Workspace, tmux_pane: &str, args: &[&str]) -> Command {
    let root = w.directory.path();
    let path = std::env::var("PATH").unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_ac"));
    command
        .arg("worker")
        .args(args)
        .current_dir(root.join("project"));
    command
        .env("AC_SLOTS", root.join("slots"))
        .env("TMUX_PANE", tmux_pane);
    command.env(
        "AC_OVERLORD",
        std::fs::read_to_string(root.join("overlord")).unwrap(),
    );
    command.env("PATH", format!("{}:{path}", root.join("bin").display()));
    command.env("SEEN", root.join("seen"));
    command
}

fn start(w: &Workspace, name: &str) -> Command {
    let store = w.store.to_str().unwrap();
    worker(
        w,
        "",
        &["start", store, &w.endpoint, name, TASK, "codex", "%1"],
    )
}

fn pass(w: &Workspace) -> Value {
    let store = w.store.to_str().unwrap();
    success(
        worker(w, "", &["pass", store, &w.endpoint, "w3"])
            .output()
            .unwrap(),
    )
}

#[test]
fn a_worker_is_recorded_before_its_window_entered_once_in_its_pane_and_followed_to_its_release() {
    let mut w = Workspace::empty();
    let stand = Overlord::start(&w, vec![]);
    w.start();
    let root = std::fs::canonicalize(w.directory.path()).unwrap();
    let (project, bin) = (root.join("project"), root.join("bin"));
    std::fs::create_dir_all(&project).unwrap();
    std::fs::create_dir_all(&bin).unwrap();
    git(&project, &["init", "--quiet"]);
    git(
        &project,
        &["commit", "--quiet", "--allow-empty", "--message", "First"],
    );
    let script = "#!/bin/sh\npwd > \"$SEEN\"\nprintf '%s\\n' \"$@\" >> \"$SEEN\"\nwhile [ ! -e \"$SEEN.go\" ]; do sleep 0.1; done\nexit 7\n";
    std::fs::write(bin.join("codex"), script).unwrap();
    std::fs::set_permissions(bin.join("codex"), PermissionsExt::from_mode(0o755)).unwrap();
    w.apply("request", "commander", json!({"operation":"open","title":"Note","body":"Write a note","requirements":"A note exists.","consumer":"commander"}));
    let tree = |slot: u8| {
        root.join(format!("slots/{slot}/tree"))
            .to_str()
            .unwrap()
            .to_owned()
    };
    let shell = |cwd: &str| {
        pane(
            "%5",
            "shell",
            "",
            "running",
            json!({"session_id":null,"pid":77,"started":5,"cwd":cwd}),
        )
    };

    for (name, panes) in [("w1", vec![]), ("w2", vec![shell("/elsewhere")])] {
        stand.set(panes);
        let refused = start(&w, name).output().unwrap();
        assert_eq!(refused.status.code(), Some(2));
    }
    let asked = stand.posts(201);
    let record: Value = serde_json::from_str(asked[1]["record"].as_str().unwrap()).unwrap();
    let request = record["request"].as_str().unwrap();
    assert_eq!(
        asked[1]["sent"],
        json!({"request_id":request,"kind":"window","target":"%1","cwd":tree(2)})
    );
    assert_eq!(
        record,
        json!({"name":"w2","host":"fixture","task":TASK,"agent":"codex","request":request,"tree":tree(2)})
    );
    assert_eq!(
        stand.posts(200).len(),
        0,
        "nothing is typed into an unlisted or moved pane"
    );

    stand.set(vec![shell(&tree(3))]);
    let starting = start(&w, "w3")
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let line = stand.post(200, 0);
    let ac = env!("CARGO_BIN_EXE_ac");
    assert_eq!(line["text"], format!("{ac} worker enter w3"));
    assert!(line["expect_session_id"].is_null() && line["id"].is_string());
    let scratch = root.join("slots/3/scratch");
    assert_eq!(
        worker(&w, "%9", &["enter", "w3"]).status().unwrap().code(),
        Some(2)
    );
    assert!(
        !scratch.join("entered").exists(),
        "another pane enters nothing"
    );
    let mut entered = worker(&w, "%5", &["enter", "w3"]).spawn().unwrap();
    let child = until("the agent mark", || {
        let pid = std::fs::read_to_string(scratch.join("agent")).ok()?;
        pid.parse::<u64>().ok()
    });
    let agent = |state: &str, more: Value| {
        let mut facts = json!({"pid":child,"started":6,"cwd":tree(3),"task":{"finished_at":9}});
        for (key, value) in more.as_object().into_iter().flatten() {
            facts[key] = value.clone();
        }
        pane("%5", "codex", "thread-9", state, facts)
    };
    stand.set(vec![agent("working", json!({"state_approx":true}))]);
    stand.rounds();
    assert_eq!(
        w.show()["sessions"],
        json!([]),
        "a guessed session id registers nothing"
    );
    stand.set(vec![agent("working", json!({}))]);
    assert_eq!(
        success(starting.wait_with_output().unwrap())["registered"],
        true
    );
    let view = w.show();
    assert_eq!(view["sessions"][0]["provider_session"], "thread-9");
    assert_eq!(
        view["grants"][0]["scope"],
        json!({"kind":"target","key":format!("task:{TASK}")})
    );
    assert_eq!(view["grants"][0]["capabilities"], json!(["work"]));

    std::fs::write(root.join("seen.go"), "").unwrap();
    assert!(entered.wait().unwrap().success());
    assert_eq!(
        worker(&w, "%5", &["enter", "w3"]).status().unwrap().code(),
        Some(2)
    );
    assert_eq!(
        std::fs::read_to_string(scratch.join("status")).unwrap(),
        "7"
    );
    let seen = std::fs::read_to_string(root.join("seen")).unwrap();
    let directories = format!(
        "--add-dir\n{}/.git\n--add-dir\n{}\n",
        project.display(),
        scratch.display()
    );
    assert!(
        seen.starts_with(&format!("{}\n", tree(3))) && seen.contains(&directories),
        "{seen}"
    );

    let basis = || w.basis();
    w.apply(
        "take",
        "w3",
        json!({"operation":"take","task":TASK,"expected":basis()}),
    );
    assert_eq!(
        pass(&w)["act"],
        "keep",
        "an agent that exited without a report keeps its slot"
    );
    w.apply("report", "w3", json!({"operation":"report","task":TASK,"expected":basis(),"sortie":"ws-take","summary":"Done.","evidence":[{"reference":"fixture","observation":"Seen."}]}));
    stand.set(vec![agent("idle", json!({"cwd":"/elsewhere"}))]);
    assert_eq!(pass(&w)["act"], "keep");
    assert_eq!(
        stand.posts(200).len(),
        1,
        "no exit is typed once the pane's facts differ"
    );
    stand.set(vec![agent("idle", json!({}))]);
    assert_eq!(pass(&w)["typed"], "/exit");
    let exit = json!({"pane":"%5","text":"/exit","submit":true,"id":format!("{}-exit", line["id"].as_str().unwrap()),"expect_session_id":"thread-9","expect_idle":true});
    assert_eq!(stand.post(200, 1), exit);
    assert_eq!(pass(&w)["act"], "close");
    assert_eq!(
        stand.posts(200)[2..],
        [
            json!({"pane":"%5","key":"C-b"}),
            json!({"pane":"%5","text":"x"})
        ]
    );
    stand.set(vec![]);
    assert_eq!(pass(&w)["act"], "release");
    assert!(w.show()["grants"][0]["revoked_at"].is_string());
    assert!(!w.credential("w3").exists() && !scratch.join("worker.json").exists());
    assert_eq!(
        worker(&w, "", &["pass", "s", "e", "w3"])
            .status()
            .unwrap()
            .code(),
        Some(2)
    );
}
