use super::Workspace;
use super::delivery::worker::{STARTER, register_starter};
use super::delivery::{Overlord, pane, until};
use super::seat_loop;
use serde_json::json;
use std::process::Command;

const TASK: &str = "ws-request-task";
#[test]
fn a_refused_window_refunds_and_rests_every_task() {
    let mut w = Workspace::empty();
    let root = w.directory.path().to_path_buf();
    seat_loop::project(&root);
    std::fs::write(root.join("seat-target-bad"), "").unwrap();
    let stand = Overlord::start(&w, vec![]);
    w.start();
    seat_loop::ready_task(&w);
    w.apply(
        "second",
        "commander",
        json!({"operation":"open","title":"Second","body":"Take it.","requirements":"Reports.","consumer":"commander","session":null}),
    );
    let told = rusqlite::Connection::open(w.store.join("worker-resume.sqlite")).unwrap();
    told.execute_batch(
        "CREATE TABLE IF NOT EXISTS seat_state(key TEXT PRIMARY KEY, value TEXT NOT NULL) STRICT;
         INSERT OR IGNORE INTO seat_state VALUES('reason','');
         CREATE TABLE told(value TEXT);
         CREATE TRIGGER tell AFTER UPDATE ON seat_state WHEN NEW.key='reason' BEGIN
           INSERT INTO told VALUES(NEW.value);
         END;",
    )
    .unwrap();
    seat_loop::enable(&w);
    let first: String = until("a refused pass", || {
        told.query_row(
            "SELECT min(rowid),value FROM told WHERE value GLOB 'start_failed*'",
            [],
            |r| r.get(1),
        )
        .ok()
    });
    let tried = [TASK, "ws-second-task"]
        .into_iter()
        .filter(|task| first.contains(task))
        .collect::<Vec<_>>();
    assert_eq!(
        tried.len(),
        1,
        "a refused window is not asked for the next task: {first}"
    );
    let refused = until("a refused start refunds with a wait", || {
        let db = rusqlite::Connection::open(w.store.join("worker-resume.sqlite")).ok()?;
        db.query_row(
            "SELECT a.last, w.cause FROM attempts a, start_waits w WHERE a.task=?1 AND a.count=0 AND w.trigger='machine'",
            [tried[0]],
            |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)),
        )
        .ok()
    });
    assert!(refused.1.contains("overlord"), "{refused:?}");
    std::thread::sleep(std::time::Duration::from_secs(5));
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
    let db = rusqlite::Connection::open(w.store.join("worker-resume.sqlite")).unwrap();
    let last: String = db
        .query_row(
            "SELECT group_concat(task||':'||last) FROM attempts",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(
        last,
        format!("{}:{}", tried[0], refused.0),
        "every task waits before the next request"
    );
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
    seat_loop::project(&root);
    let agents = root.join("agents.json");
    let whole = std::fs::read(&agents).unwrap();
    std::fs::write(&agents, "{not json").unwrap();
    let stand = Overlord::start(&w, vec![]);
    w.start();
    seat_loop::ready_task(&w);
    seat_loop::enable(&w);
    seat_loop::held_after(&w, &stand, "", "skip_error");
    std::fs::write(&agents, whole).unwrap();
    until("the start once the file is whole", || {
        stand.requested_window().then_some(())
    });
    w.stop();
}

fn quota(left: u64) -> serde_json::Value {
    json!({"accounts":[{"id":"codex:1a40d318853e04e906f7","provider":"codex","updated_at":std::time::UNIX_EPOCH.elapsed().unwrap().as_millis() as u64,"windows":[{"remaining":left}]}]})
}

#[test]
fn a_fault_that_passes_delays_the_start_for_one_wait_only() {
    for fault in [
        "usage",
        "observer",
        "cut login",
        "no login",
        "locked cursor",
        "exhausted",
        "one task",
    ] {
        let mut w = Workspace::empty();
        let root = w.directory.path().to_path_buf();
        seat_loop::project(&root);
        let login = root.join("codex-home/auth.json");
        let whole = std::fs::read(&login).unwrap();
        let places = root.join("repositories.json");
        let mapped = std::fs::read(&places).unwrap();
        let stand = Overlord::start(&w, vec![]);
        w.start();
        seat_loop::ready_task(&w);
        let cursor = rusqlite::Connection::open(w.store.join("worker-rotation.sqlite")).unwrap();
        match fault {
            "usage" => stand.quota_feed(|| None),
            "observer" => stand.extensions(vec![]),
            "cut login" => std::fs::write(&login, "{\"tok").unwrap(),
            "no login" => std::fs::rename(&login, root.join("kept")).unwrap(),
            "exhausted" => stand.quotas(quota(0)),
            "one task" => std::fs::write(&places, "{}").unwrap(),
            _ => cursor.execute_batch("BEGIN EXCLUSIVE").unwrap(),
        }
        seat_loop::enable(&w);
        let db = until("the ledger", || {
            rusqlite::Connection::open(w.store.join("worker-resume.sqlite")).ok()
        });
        let left: i64 = until(fault, || {
            let sql =
                "SELECT deadline-unixepoch('now') FROM start_waits WHERE (trigger='machine')=?1";
            db.query_row(sql, [fault != "one task"], |r| r.get(0)).ok()
        });
        assert!((1..=30).contains(&left), "{fault}: {left} s");
        assert!(!stand.requested_window(), "{fault}");
        let scope = if fault == "one task" { "task" } else { "retry" };
        for prefix in ["start_failed", "backoff"] {
            until(prefix, || {
                let seat = w.show()["seat"].clone();
                let said = seat["reason"].as_str()?.starts_with(prefix);
                assert!(!said || seat["failing"] == scope, "{fault}: {seat}");
                (said || prefix == "start_failed").then_some(())
            });
        }
        match fault {
            "usage" => stand.quotas(quota(75)),
            "exhausted" => stand.quotas(quota(75)),
            "one task" => std::fs::write(&places, &mapped).unwrap(),
            "observer" => stand.extensions(vec![json!({"id":"codex","kind":"agent","builtin":true,"enabled":true,"missing_requires":[]})]),
            "cut login" => std::fs::write(&login, &whole).unwrap(),
            "no login" => std::fs::rename(root.join("kept"), &login).unwrap(),
            _ => cursor.execute_batch("ROLLBACK").unwrap(),
        }
        db.execute("UPDATE start_waits SET deadline=0", []).unwrap();
        until(fault, || stand.requested_window().then_some(()));
        w.stop();
    }
}

#[test]
fn a_skip_naming_a_machine_blocks_the_start_while_this_machines_own_name_is_unread() {
    let mut w = Workspace::empty();
    let root = w.directory.path().to_path_buf();
    seat_loop::project(&root);
    let before = std::fs::read_to_string(root.join("agents.json")).unwrap();
    let stand = Overlord::start(&w, vec![]);
    // The roster does not parse, so this machine cannot learn its own name.
    stand.set_peers(vec![json!("broken")]);
    w.start();
    seat_loop::ready_task(&w);
    w.apply(
        "seat-on",
        "commander",
        json!({"operation":"seat_loop","enabled":true,"skip":["codex@elsewhere"],"reason":"Turn it on","expected":0}),
    );
    super::delivery::until("the tick to stop on the unread name", || {
        let view = w.show();
        assert!(
            !stand.requested_window(),
            "a window was requested without the machine's name"
        );
        view["seat"]["reason"]
            .as_str()?
            .starts_with("skip_host: ")
            .then_some(())
    });
    // Neither guessed on nor off: the configuration was not rewritten.
    assert_eq!(
        std::fs::read_to_string(root.join("agents.json")).unwrap(),
        before
    );
    w.stop();
}

#[test]
fn the_loop_follows_a_main_rotation_through_the_store_credential() {
    let mut w = Workspace::empty();
    let root = w.directory.path().to_path_buf();
    seat_loop::project(&root);
    let stand = Overlord::start(&w, vec![]);
    w.start();
    register_starter(&w);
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
    seat_loop::enable(&w);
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
    super::delivery::worker_helpers::registered(&w, &entry_name);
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
