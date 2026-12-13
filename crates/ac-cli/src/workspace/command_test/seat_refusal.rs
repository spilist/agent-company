use super::Workspace;
use super::delivery::{Overlord, pane, until};
use serde_json::json;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::Command;

const TASK: &str = "ws-request-task";
const STARTER: &str = "z-main";
const AGENT: &str = "#!/bin/sh\npwd > seen\nprintf '%s\\n' \"$@\" >> seen\nenv | cut -d= -f1 > seen.env\nn=0\nwhile [ ! -e go ] && [ $n -lt 600 ]; do sleep 0.1; n=$((n+1)); done\nexit 7\n";

fn git(project: &Path, args: &[&str]) {
    let identity = ["-c", "user.name=F", "-c", "user.email=f@example.test"];
    let mut git = Command::new("git");
    git.arg("-C").arg(project).args(identity).args(args);
    assert!(git.status().unwrap().success());
}

#[test]
fn a_refused_window_refunds_and_retries_with_backoff() {
    let mut w = Workspace::empty();
    let root = w.directory.path().to_path_buf();
    let project = root.join("project");
    std::fs::create_dir_all(&project).unwrap();
    std::fs::create_dir_all(root.join("bin")).unwrap();
    git(&project, &["init", "--quiet"]);
    git(
        &project,
        &["commit", "--quiet", "--allow-empty", "--message", "First"],
    );
    std::fs::write(root.join("bin/codex"), AGENT).unwrap();
    std::fs::set_permissions(root.join("bin/codex"), PermissionsExt::from_mode(0o755)).unwrap();
    std::fs::write(
        root.join("repositories.json"),
        json!({"ac": project}).to_string(),
    )
    .unwrap();
    std::fs::create_dir(root.join("codex-home")).unwrap();
    std::fs::write(
        root.join("codex-home/auth.json"),
        json!({"tokens":{"account_id":"account-private"}}).to_string(),
    )
    .unwrap();
    std::fs::write(
        root.join("agents.json"),
        json!([{"agent":"codex","account":"codex:1a40d318853e04e906f7","enabled":true}])
            .to_string(),
    )
    .unwrap();
    std::fs::write(root.join("seat-enabled"), "").unwrap();
    std::fs::write(root.join("resume-enabled"), "").unwrap();
    std::fs::write(root.join("seat-target-bad"), "").unwrap();
    let stand = Overlord::start(&w, vec![]);
    w.start();
    w.apply(
        "starter",
        "commander",
        json!({"operation":"register","session":STARTER,"engine":"claude","provider_session":"main","label":STARTER}),
    );
    assert!(
        Command::new(env!("CARGO_BIN_EXE_ac"))
            .args(["workspace", "key"])
            .arg(&w.store)
            .arg(STARTER)
            .output()
            .unwrap()
            .status
            .success()
    );
    w.apply(
        "request",
        "commander",
        json!({"operation":"open","title":"Seat work","body":"Take it.","requirements":"Reports.","consumer":"commander","session":null}),
    );
    let source = w.show()["comments"][0]["source"].clone();
    w.apply(
        "manage",
        "commander",
        json!({"operation":"grant","session":STARTER,"scope":{"kind":"company"},"capabilities":["manage","work"],"source":source,"reason":"Main manages"}),
    );
    w.apply(
        "commission",
        "commander",
        json!({"operation":"commission","role":"main","sessions":[STARTER],"scope":{"kind":"company"},"capabilities":["manage","work"],"source":source,"reason":"Main owns returned conversations"}),
    );
    w.apply(
        "bind",
        STARTER,
        json!({"operation":"bind","commission":"commission","generation":0,"session":STARTER,"reason":"Main is active","evidence":[{"reference":"fixture","observation":"Main is registered"}]}),
    );
    w.apply(
        "seat-on",
        "commander",
        json!({"operation":"seat_loop","enabled":true,"skip":[],"reason":"Turn it on","expected":0}),
    );
    until("refused starts refund with backoff", || {
        let db = rusqlite::Connection::open(w.store.join("worker-resume.sqlite")).ok()?;
        let row: Option<(i64, i64)> = db
            .query_row(
                "SELECT a.count, r.failures FROM attempts a JOIN retry_after r ON r.task=a.task WHERE a.task=?1",
                [TASK],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .ok();
        row.filter(|(count, failures)| *count == 0 && *failures == 2)
    });
    std::thread::sleep(std::time::Duration::from_secs(1));
    assert!(stand.posts(201).is_empty(), "no window was ever created");
    let view = w.show();
    let retry_reason = view["seat"]["reason"].as_str().unwrap();
    assert!(
        retry_reason.starts_with("start_failed") || retry_reason.starts_with("backoff"),
        "the loop names its retry state: {retry_reason}"
    );
    if retry_reason.starts_with("start_failed") {
        assert!(
            retry_reason.contains("overlord"),
            "the screen shows the cause: {retry_reason}"
        );
    }
    assert!(
        retry_reason.contains(" (at "),
        "the reason carries its time: {retry_reason}"
    );
    let cooldown: Option<i64> = {
        let db = rusqlite::Connection::open(w.store.join("worker-resume.sqlite")).unwrap();
        db.query_row(
            "SELECT json_extract(value,'$.deadline') FROM seat_state WHERE key='backoff:ws-request-task'",
            [],
            |r| r.get(0),
        )
        .ok()
    };
    assert!(cooldown.is_some(), "the refusal left a per-task backoff");
    let db = rusqlite::Connection::open(w.store.join("worker-resume.sqlite")).unwrap();
    let confirmed: i64 = db
        .query_row(
            "SELECT COUNT(*) FROM seat_starts WHERE state='confirmed'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(confirmed, 0, "no confirmed start from refusals");
    w.stop();
}

#[test]
fn a_broken_skip_mirror_blocks_the_start() {
    let mut w = Workspace::empty();
    let root = w.directory.path().to_path_buf();
    let project = root.join("project");
    std::fs::create_dir_all(&project).unwrap();
    std::fs::create_dir_all(root.join("bin")).unwrap();
    git(&project, &["init", "--quiet"]);
    git(
        &project,
        &["commit", "--quiet", "--allow-empty", "--message", "First"],
    );
    std::fs::write(root.join("bin/codex"), AGENT).unwrap();
    std::fs::set_permissions(root.join("bin/codex"), PermissionsExt::from_mode(0o755)).unwrap();
    std::fs::write(
        root.join("repositories.json"),
        json!({"ac": project}).to_string(),
    )
    .unwrap();
    std::fs::create_dir(root.join("codex-home")).unwrap();
    std::fs::write(
        root.join("codex-home/auth.json"),
        json!({"tokens":{"account_id":"account-private"}}).to_string(),
    )
    .unwrap();
    std::fs::write(root.join("agents.json"), "{not json").unwrap();
    std::fs::write(root.join("seat-enabled"), "").unwrap();
    std::fs::write(root.join("resume-enabled"), "").unwrap();
    let stand = Overlord::start(&w, vec![]);
    w.start();
    w.apply(
        "starter",
        "commander",
        json!({"operation":"register","session":STARTER,"engine":"claude","provider_session":"main","label":STARTER}),
    );
    assert!(
        Command::new(env!("CARGO_BIN_EXE_ac"))
            .args(["workspace", "key"])
            .arg(&w.store)
            .arg(STARTER)
            .output()
            .unwrap()
            .status
            .success()
    );
    w.apply(
        "request",
        "commander",
        json!({"operation":"open","title":"Seat work","body":"Take it.","requirements":"Reports.","consumer":"commander","session":null}),
    );
    let source = w.show()["comments"][0]["source"].clone();
    w.apply(
        "manage",
        "commander",
        json!({"operation":"grant","session":STARTER,"scope":{"kind":"company"},"capabilities":["manage","work"],"source":source,"reason":"Main manages"}),
    );
    w.apply(
        "commission",
        "commander",
        json!({"operation":"commission","role":"main","sessions":[STARTER],"scope":{"kind":"company"},"capabilities":["manage","work"],"source":source,"reason":"Main owns returned conversations"}),
    );
    w.apply(
        "bind",
        STARTER,
        json!({"operation":"bind","commission":"commission","generation":0,"session":STARTER,"reason":"Main is active","evidence":[{"reference":"fixture","observation":"Main is registered"}]}),
    );
    w.apply(
        "seat-on",
        "commander",
        json!({"operation":"seat_loop","enabled":true,"skip":[],"reason":"Turn it on","expected":0}),
    );
    std::thread::sleep(std::time::Duration::from_secs(5));
    assert!(
        stand.posts(201).is_empty(),
        "a broken skip mirror must not start the wrong CLI"
    );
    let reason = w.show()["seat"]["reason"].as_str().unwrap().to_owned();
    assert!(
        reason.starts_with("skip_error"),
        "the tick names the mirror failure: {reason}"
    );
    w.stop();
}

#[test]
fn the_loop_follows_a_main_rotation_through_the_store_credential() {
    let mut w = Workspace::empty();
    let root = w.directory.path().to_path_buf();
    let project = root.join("project");
    std::fs::create_dir_all(&project).unwrap();
    std::fs::create_dir_all(root.join("bin")).unwrap();
    git(&project, &["init", "--quiet"]);
    git(
        &project,
        &["commit", "--quiet", "--allow-empty", "--message", "First"],
    );
    std::fs::write(root.join("bin/codex"), AGENT).unwrap();
    std::fs::set_permissions(root.join("bin/codex"), PermissionsExt::from_mode(0o755)).unwrap();
    std::fs::write(
        root.join("repositories.json"),
        json!({"ac": project}).to_string(),
    )
    .unwrap();
    std::fs::create_dir(root.join("codex-home")).unwrap();
    std::fs::write(
        root.join("codex-home/auth.json"),
        json!({"tokens":{"account_id":"account-private"}}).to_string(),
    )
    .unwrap();
    std::fs::write(
        root.join("agents.json"),
        json!([{"agent":"codex","account":"codex:1a40d318853e04e906f7","enabled":true}])
            .to_string(),
    )
    .unwrap();
    std::fs::write(root.join("seat-enabled"), "").unwrap();
    std::fs::write(root.join("resume-enabled"), "").unwrap();
    let stand = Overlord::start(&w, vec![]);
    w.start();
    w.apply(
        "starter",
        "commander",
        json!({"operation":"register","session":STARTER,"engine":"claude","provider_session":"main","label":STARTER}),
    );
    assert!(
        Command::new(env!("CARGO_BIN_EXE_ac"))
            .args(["workspace", "key"])
            .arg(&w.store)
            .arg(STARTER)
            .output()
            .unwrap()
            .status
            .success()
    );
    w.apply(
        "request",
        "commander",
        json!({"operation":"open","title":"Seat work","body":"Take it.","requirements":"Reports.","consumer":"commander","session":null}),
    );
    let source = w.show()["comments"][0]["source"].clone();
    w.apply(
        "manage",
        "commander",
        json!({"operation":"grant","session":STARTER,"scope":{"kind":"company"},"capabilities":["manage","work"],"source":source,"reason":"Main manages"}),
    );
    w.apply(
        "relay",
        "commander",
        json!({"operation":"register","session":"main2","engine":"claude","provider_session":"main2","label":"main2"}),
    );
    w.apply(
        "commission",
        "commander",
        json!({"operation":"commission","role":"main","sessions":[STARTER,"main2"],"scope":{"kind":"company"},"capabilities":["manage","work"],"source":source,"reason":"Main owns returned conversations"}),
    );
    w.apply(
        "bind",
        STARTER,
        json!({"operation":"bind","commission":"commission","generation":0,"session":STARTER,"reason":"Main is active","evidence":[{"reference":"fixture","observation":"Main is registered"}]}),
    );
    assert!(
        Command::new(env!("CARGO_BIN_EXE_ac"))
            .args(["workspace", "key"])
            .arg(&w.store)
            .arg("main2")
            .output()
            .unwrap()
            .status
            .success()
    );
    w.apply(
        "rebind",
        STARTER,
        json!({"operation":"bind","commission":"commission","generation":1,"session":"main2","reason":"Rotation","evidence":[{"reference":"fixture","observation":"Successor enrolled"}]}),
    );
    stand.set(vec![pane(
        "%5",
        "shell",
        "",
        "running",
        json!({"pid":77,"started":5,"cwd":root.join("slots/1")}),
    )]);
    w.apply(
        "seat-on",
        "commander",
        json!({"operation":"seat_loop","enabled":true,"skip":[],"reason":"Turn it on","expected":0}),
    );
    let (created, _record) = super::delivery::worker_helpers::worker_record(&stand, TASK);
    assert!(
        !created["record"].as_str().unwrap().is_empty(),
        "the tick followed the rotation and started"
    );
    let entered = super::delivery::worker_helpers::worker_entry(&stand);
    let entry_name = entered["text"]
        .as_str()
        .unwrap()
        .split_whitespace()
        .last()
        .unwrap()
        .to_owned();
    let worker_files = root.join("slots/1/tree/.worker/.ac");
    std::fs::write(worker_files.join("agent"), "123").unwrap();
    stand.set(vec![pane(
        "%5",
        "codex",
        "native-seat",
        "running",
        json!({"pid":123,"started":6,"cwd":root.join("slots/1"),"task":{"finished_at":null}}),
    )]);
    until("worker registration", || {
        w.credential(&entry_name).exists().then_some(())
    });
    w.apply(
        "seat-take",
        &entry_name,
        json!({"operation":"take","task":TASK,"expected":w.basis()}),
    );
    let sortie = w.show()["journal"]["tasks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == TASK)
        .unwrap()["sorties"]
        .as_array()
        .unwrap()
        .last()
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_owned();
    w.apply(
        "seat-report",
        &entry_name,
        json!({"operation":"report","task":TASK,"expected":w.basis(),"sortie":sortie,"summary":"Rotation did not strand me.","evidence":[{"reference":"fixture","observation":"In flight worker followed"}]}),
    );
    let reported = w.show();
    assert_eq!(
        reported["journal"]["tasks"]
            .as_array()
            .unwrap()
            .iter()
            .find(|t| t["id"] == TASK)
            .unwrap()["state"]["phase"],
        "reported",
        "the in flight worker was followed to a report after rotation"
    );
    w.stop();
}
