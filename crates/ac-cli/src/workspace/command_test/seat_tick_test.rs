use super::Workspace;
use super::delivery::{Overlord, pane, until};
use serde_json::{Value, json};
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
fn the_controller_starts_one_worker_for_a_ready_task_and_it_reports_without_main() {
    pickup("codex", false);
}

#[path = "seat_discovery.rs"]
pub(crate) mod discovery;

#[path = "go_profiles.rs"]
mod go_profiles;

use discovery::{pickup, pickup_with};
fn pickup_through(cli: &str, discover: bool, before_enable: impl FnOnce(&Workspace, &Overlord), before_enter: impl FnOnce(&Path, &Overlord, &Value)) {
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
    if discover {
        discovery::install(&root, &stand, cli);
    }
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
        "other",
        "commander",
        json!({"operation":"discuss","target":{"kind":"task","id":TASK},"body":"Another discussion","session":null}),
    );
    let cwd = if discover {
        root.join("slots/1/tree")
    } else {
        root.join("slots/1")
    };
    stand.set(vec![pane(
        "%5",
        "shell",
        "",
        "running",
        json!({"pid":77,"started":5,"cwd":cwd}),
    )]);
    std::thread::sleep(std::time::Duration::from_secs(3));
    assert!(
        stand.posts(201).is_empty(),
        "a disabled loop starts nothing"
    );
    before_enable(&w, &stand);
    w.apply(
        "seat-on",
        "commander",
        json!({"operation":"seat_loop","enabled":true,"skip":[],"reason":"Turn it on","expected":0}),
    );
    let (_created, record) = super::delivery::worker_helpers::worker_record(&stand, TASK);
    assert_eq!(record["agent"], cli);
    assert_eq!(record["resume_report"], Value::Null);
    std::thread::sleep(std::time::Duration::from_secs(3));
    assert_eq!(stand.posts(201).len(), 1, "one window only");
    let entered = super::delivery::worker_helpers::worker_entry(&stand);
    let entry_name = entered["text"]
        .as_str()
        .unwrap()
        .split_whitespace()
        .last()
        .unwrap()
        .to_owned();
    let worker_files = root.join("slots/1/tree/.worker/.ac");
    if discover {
        before_enter(&root, &stand, &record);
        discovery::enter(&root, &root, cli, &entry_name);
        w.stop();
        return;
    }
    std::fs::write(worker_files.join("agent"), "123").unwrap();
    stand.set(vec![pane(
        "%5",
        "codex",
        "native-seat",
        "running",
        json!({"pid":123,"started":6,"cwd":cwd,"task":{"finished_at":null}}),
    )]);
    until("worker registration", || {
        w.credential(&entry_name).exists().then_some(())
    });
    w.apply(
        "seat-take",
        &entry_name,
        json!({"operation":"take","task":TASK,"expected":w.basis()}),
    );
    let taken = w.show();
    let row = &taken["seat"]["machines"][0]["agents"][0];
    assert_eq!(row["pickup"], "unobserved");
    let task = taken["journal"]["tasks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == TASK)
        .unwrap();
    assert_eq!(task["state"]["phase"], "running");
    let latest = task["sorties"].as_array().unwrap().last().unwrap();
    assert_eq!(latest["owner"], entry_name);
    let sortie = &latest["id"];
    w.apply(
        "seat-report",
        &entry_name,
        json!({"operation":"report","task":TASK,"expected":w.basis(),"sortie":sortie,"summary":"Seat loop started me and I reported.","evidence":[{"reference":"fixture","observation":"One loop start reported"}]}),
    );
    let reported = w.show();
    let codex = &reported["seat"]["machines"][0]["agents"][0];
    assert_eq!(codex["pickup"], "in_use", "{codex}");
    assert_eq!(codex["last"]["task"], TASK);
    assert_eq!(
        reported["journal"]["tasks"][0]["state"]["phase"],
        "reported"
    );
    w.stop();
    for missing in ["key", "target"] {
        std::fs::write(root.join("seat-missing"), missing).unwrap();
        w.start();
        let paused = w.show();
        assert_eq!(paused["seat"]["enabled"], true);
        let row = &paused["seat"]["machines"][0]["agents"][0];
        assert_eq!(row["last"]["task"], TASK);
        assert_eq!(row["pickup"], "unobserved", "{missing}");
        w.stop();
    }
}

#[test]
fn the_loop_starts_nothing_without_takeable_work_and_notes_it() {
    let mut w = Workspace::empty();
    let root = w.directory.path().to_path_buf();
    std::fs::create_dir_all(root.join("bin")).unwrap();
    std::fs::write(root.join("bin/codex"), AGENT).unwrap();
    std::fs::set_permissions(root.join("bin/codex"), PermissionsExt::from_mode(0o755)).unwrap();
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
    std::thread::sleep(std::time::Duration::from_secs(3));
    assert!(
        stand.posts(201).is_empty(),
        "no window without takeable work"
    );
    let view = w.show();
    assert_eq!(view["seat"]["enabled"], true);
    w.stop();
}

#[test]
fn a_momentary_cli_outage_refunds_instead_of_sunsetting_the_task() {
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
    let agents = root.join("agents.json");
    std::fs::write(
        &agents,
        json!([{"agent":"codex","account":"codex:1a40d318853e04e906f7","enabled":true}])
            .to_string(),
    )
    .unwrap();
    std::fs::write(root.join("seat-enabled"), "").unwrap();
    std::fs::write(root.join("resume-enabled"), "").unwrap();
    std::fs::write(
        &agents,
        json!([{"agent":"codex","account":"codex:1a40d318853e04e906f7","enabled":false}])
            .to_string(),
    )
    .unwrap();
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
    std::thread::sleep(std::time::Duration::from_secs(7));
    assert!(stand.posts(201).is_empty(), "no window during the outage");
    let db = rusqlite::Connection::open(w.store.join("worker-resume.sqlite")).unwrap();
    let count: Option<i64> = db
        .query_row("SELECT count FROM attempts WHERE task=?1", [TASK], |r| {
            r.get(0)
        })
        .ok();
    assert_eq!(count, Some(0), "pre-slot failure refunded: {count:?}");
    let reason = w.show()["seat"]["reason"].as_str().unwrap_or("").to_owned();
    assert!(
        reason.starts_with("backoff until ") || reason.starts_with("cooldown until "),
        "waiting names its deadline: {reason}"
    );
    std::fs::write(
        &agents,
        json!([{"agent":"codex","account":"codex:1a40d318853e04e906f7","enabled":true}])
            .to_string(),
    )
    .unwrap();
    stand.set(vec![pane(
        "%5",
        "shell",
        "",
        "running",
        json!({"pid":77,"started":5,"cwd":root.join("slots/1")}),
    )]);
    let (created, _record) = super::delivery::worker_helpers::worker_record(&stand, TASK);
    assert!(
        !created["record"].as_str().unwrap().is_empty(),
        "same task starts after the outage heals"
    );
    w.apply(
        "seat-skip",
        "commander",
        json!({"operation":"seat_loop","enabled":true,"skip":["codex"],"reason":"Skip Codex","expected":1}),
    );
    let mirrored = until("skip mirror", || {
        let value: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&agents).ok()?).ok()?;
        (value[0]["enabled"] == false).then_some(value)
    });
    assert_eq!(
        mirrored[0]["enabled"], false,
        "skip mirrored to enabled flag"
    );
    w.stop();
}

#[test]
fn an_unskipped_cli_returns_after_a_failed_file_replacement() {
    let mut w = Workspace::empty();
    let root = w.directory.path().to_path_buf();
    std::fs::create_dir_all(root.join("bin")).unwrap();
    std::fs::write(root.join("bin/codex"), AGENT).unwrap();
    std::fs::set_permissions(root.join("bin/codex"), PermissionsExt::from_mode(0o755)).unwrap();
    let agents = root.join("agents.json");
    std::fs::write(
        &agents,
        json!([{"agent":"codex","account":"codex:1a40d318853e04e906f7","enabled":true}])
            .to_string(),
    )
    .unwrap();
    std::fs::write(root.join("seat-enabled"), "").unwrap();
    std::fs::write(root.join("resume-enabled"), "").unwrap();
    let _stand = Overlord::start(&w, vec![]);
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
        "seat-skip",
        "commander",
        json!({"operation":"seat_loop","enabled":true,"skip":["codex"],"reason":"Skip Codex","expected":0}),
    );
    until("skip mirror", || {
        let value: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&agents).ok()?).ok()?;
        (value[0]["enabled"] == false).then_some(value)
    });
    std::fs::create_dir(root.join("agents.json.tmp")).unwrap();
    w.apply(
        "seat-unskip",
        "commander",
        json!({"operation":"seat_loop","enabled":true,"skip":[],"reason":"Unskip","expected":1}),
    );
    until("skip error recorded", || {
        w.show()["seat"]["reason"]
            .as_str()
            .unwrap_or("")
            .starts_with("skip_error")
            .then_some(())
    });
    let skip: String = rusqlite::Connection::open(w.store.join("worker-resume.sqlite"))
        .unwrap()
        .query_row("SELECT value FROM seat_state WHERE key='skip'", [], |r| {
            r.get(0)
        })
        .unwrap();
    assert!(skip.contains("codex"), "restore value kept: {skip}");
    std::fs::remove_dir(root.join("agents.json.tmp")).unwrap();
    until("restore mirror", || {
        let value: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&agents).ok()?).ok()?;
        (value[0]["enabled"] == true).then_some(value)
    });
    w.stop();
}
