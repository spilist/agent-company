use super::Workspace;
use super::delivery::Overlord;
use super::delivery::worker::STARTER;
use super::seat_loop;
use serde_json::json;
use std::process::Command;

#[test]
fn ten_recorded_slots_count_only_the_claimable_five() {
    let mut w = Workspace::empty();
    let root = w.directory.path().to_path_buf();
    seat_loop::project(&root);
    let claim = |owner: &str| -> serde_json::Value {
        let output = Command::new(env!("CARGO_BIN_EXE_ac"))
            .args(["slot", "claim"])
            .arg(root.join("project"))
            .arg(owner)
            .env("AC_SLOTS", root.join("slots"))
            .env("AC_SLOT_COUNT", "10")
            .env("HOME", &root)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "claim {owner}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        serde_json::from_slice(&output.stdout).unwrap()
    };
    let fillers: Vec<_> = (0..5).map(|i| claim(&format!("filler-{i}"))).collect();
    let stand = Overlord::start(&w, vec![]);
    w.start();
    seat_loop::ready_task(&w);
    let token = std::fs::read_to_string(w.credential(STARTER)).unwrap();
    std::fs::write(
        root.join("seat.key"),
        format!("{STARTER}:{}\n", "0".repeat(64)),
    )
    .unwrap();
    w.stop();
    w.start();
    seat_loop::enable(&w);
    let invalid_key = "authenticate main: invalid seat key";
    seat_loop::held_after(&w, &stand, "", invalid_key);
    assert_eq!(w.show()["seat"]["failing"], "act");
    std::fs::write(root.join("seat.key"), format!("{token}\n")).unwrap();
    let view = seat_loop::held_after(&w, &stand, invalid_key, "slots_full");
    assert!(view["seat"].get("failing").is_none(), "{}", view["seat"]);
    // An earlier start of the task keeps a sixth recorded slot; with one claimable slot free the
    // tick refuses the task as already held and records the grounds the board shows for it.
    let task = view["journal"]["tasks"][0]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let hash: String = {
        use sha2::{Digest, Sha256};
        Sha256::digest(task.as_bytes())
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect()
    };
    let earlier = format!("ar-{}-1", &hash[..16]);
    assert_eq!(claim(&earlier)["slot"], 6);
    let released = Command::new(env!("CARGO_BIN_EXE_ac"))
        .args([
            "slot",
            "release",
            fillers[4]["token"].as_str().unwrap(),
            "--discard",
        ])
        .env("AC_SLOTS", root.join("slots"))
        .env("AC_SLOT_COUNT", "10")
        .output()
        .unwrap();
    assert!(released.status.success());
    let grounds = format!("slot_held {task}: {earlier} in slot 6");
    let view = seat_loop::held_after(&w, &stand, "slots_full", &grounds);
    let pool = view["idle_offer"]["held"]
        .as_array()
        .unwrap()
        .iter()
        .find(|h| h["task"] == task)
        .unwrap();
    assert_eq!(pool["grounds"], grounds);
    let row = view["goals"][0]["work"]
        .as_array()
        .unwrap()
        .iter()
        .find(|w| w["task"] == task)
        .unwrap();
    assert_eq!(row["start"]["grounds"], grounds);
    assert!(view["home"]["blocked"].to_string().contains(&earlier));
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    db.execute_batch("CREATE TABLE landing_checks(report TEXT PRIMARY KEY,snapshot TEXT);
        CREATE TABLE landing_progress(task TEXT PRIMARY KEY,report TEXT,status TEXT);
        CREATE TABLE landing_install_fence(task TEXT,report TEXT);
        INSERT INTO landing_progress VALUES('l1','r1','active'),('l2','r2','active'),('l3','r3','active');
        INSERT INTO landing_checks SELECT report,'{\"ready\":true}' FROM landing_progress;
        INSERT INTO tasks SELECT p.task,t.mission,json_set(t.document,'$.id',p.task,'$.state.phase','reported','$.latest_report',p.report) FROM landing_progress p,tasks t;").unwrap();
    seat_loop::held_after(&w, &stand, &grounds, "landing");
    std::fs::write(
        root.join("seat.key"),
        format!("{STARTER}:{}\n", "0".repeat(64)),
    )
    .unwrap();
    seat_loop::held_after(&w, &stand, "landing", invalid_key);
    assert_eq!(w.show()["seat"]["failing"], "act", "a slot is free");
    std::fs::write(w.credential(STARTER), format!("{STARTER}:broken\n")).unwrap();
    let damaged = "authenticate main: Invalid credential file; restore or rotate it explicitly";
    let view = seat_loop::held_after(&w, &stand, invalid_key, damaged);
    assert_eq!(view["seat"]["failing"], "act");
    w.stop();
}

fn blocked(w: &Workspace, task: &str) -> serde_json::Value {
    let home = w.show()["home"].clone();
    let rows = home["blocked"].as_array().unwrap();
    rows.iter()
        .find(|row| row["task"] == task)
        .cloned()
        .unwrap_or_default()
}

fn look(w: &Workspace) -> String {
    let output = Command::new(env!("CARGO_BIN_EXE_ac"))
        .args(["workspace", "look"])
        .arg(&w.endpoint)
        .arg(w.credential("commander"))
        .output()
        .unwrap();
    String::from_utf8(output.stdout).unwrap()
}

#[test]
fn home_and_look_explain_a_lost_worker_a_wait_and_frozen_checks() {
    let mut w = Workspace::new();
    w.stop();
    let stand = Overlord::start(
        &w,
        vec![super::delivery::pane(
            "%1",
            "codex",
            "fixture-worker-a",
            "working",
            json!({}),
        )],
    );
    w.start();
    w.open();
    let task = "ws-request-task";
    let take = w.apply(
        "pick",
        "worker-a",
        json!({"operation":"take","task":task,"expected":w.basis()}),
    );
    assert!(blocked(&w, task).is_null(), "moving work is not blocked");
    stand.set(vec![]);
    w.apply(
        "progress",
        "commander",
        json!({"operation":"comment","thread":task,"body":"How far is it?"}),
    );
    super::delivery::until("the closed pane", || {
        (!blocked(&w, task).is_null()).then_some(())
    });
    let lost = blocked(&w, task);
    assert_eq!(lost["state"], "stopped");
    assert_eq!(lost["who"], "worker-a");
    assert!(
        lost["reason"].as_str().unwrap().contains("pane closed"),
        "{lost}"
    );
    w.read_message("worker-a", "progress", "How far is it?");
    w.apply("pause", "worker-a", json!({"operation":"wait","task":task,"expected":w.basis(),"sortie":take["result"]["key"],"reason":"Report summary differs","resume_when":"main releases the slot","uncertain":false}));
    let waiting = blocked(&w, task);
    assert_eq!(waiting["who"], "worker-a");
    assert_eq!(waiting["reason"], "main releases the slot");
    assert_eq!(w.show()["waiting"][0]["why"], waiting["reason"]);
    w.apply("faults","worker-b",json!({"operation":"observe","valid_seconds":600,"readings":[
        {"subject":"red main","level":"attention","summary":"merges frozen"},
        {"subject":"Remote worker · peer","level":"attention","summary":"service PATH missing CLI · 403"}
    ]}));
    let attention = w.show()["home"]["stalled"]["attention"].to_string();
    assert!(
        attention.contains("red main · merges frozen"),
        "{attention}"
    );
    let db = rusqlite::Connection::open(w.store.join("worker-resume.sqlite")).unwrap();
    db.execute_batch("CREATE TABLE seat_state(key TEXT PRIMARY KEY,value TEXT); INSERT INTO seat_state VALUES('reason','restart limit reached · ws-ready-task');").unwrap();
    let lines = look(&w);
    for expected in [
        "ready 0 reported 0 waiting 1",
        "main releases the slot",
        "restart limit reached · ws-ready-task",
        "red main",
        "merges frozen",
        "PATH missing CLI · 403",
    ] {
        assert!(lines.contains(expected), "{expected} missing in {lines}");
    }
    assert!(!lines.contains("Report summary differs"), "{lines}");
}

fn queued_report(evidence: serde_json::Value, snapshot: &serde_json::Value) -> serde_json::Value {
    let mut w = Workspace::new();
    w.open();
    let task = "ws-request-task";
    let take = w.apply(
        "pick",
        "worker-a",
        json!({"operation":"take","task":task,"expected":w.basis()}),
    );
    w.apply("deliver", "worker-a", json!({"operation":"report","task":task,"expected":w.basis(),"sortie":take["result"]["key"],"summary":"Done","commit":"b".repeat(40),"evidence":evidence,"gate":{"status":"pass","observation":"cargo xtask verify passed"}}));
    w.stop();
    std::fs::write(w.directory.path().join("builtin-landing"), "").unwrap();
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    db.execute_batch("CREATE TABLE landing_progress(task TEXT PRIMARY KEY,report TEXT,status TEXT); CREATE TABLE landing_checks(report TEXT PRIMARY KEY,snapshot TEXT);
        INSERT INTO landing_progress SELECT id,json_extract(document,'$.latest_report'),'active' FROM tasks;").unwrap();
    db.execute(
        "INSERT INTO landing_checks SELECT report,?1 FROM landing_progress",
        [snapshot.to_string()],
    )
    .unwrap();
    w.start();
    let row = blocked(&w, task);
    assert_eq!(w.show()["waiting"][0]["standing"], row["reason"]);
    w.stop();
    row
}

#[test]
fn home_shows_queue_steps_and_reports_the_queue_refuses() {
    let row = |mode: &str| json!({"reference":"ac:queue","observation":mode});
    let fixture = json!({"reference":"fixture","observation":"x"});
    let publishing = json!({"publishing":true});
    let (ready, held) = (json!({"ready":true}), json!({"blocked":"older hold"}));
    let twice = json!([row("routine"), row("routine")]);
    for (evidence, snapshot, state, reason) in [
        (
            json!([row("routine")]),
            &publishing,
            "queued",
            "Check publication",
        ),
        (
            json!([row("decision")]),
            &ready,
            "queued",
            "Check final verification",
        ),
        (
            json!([row("routine")]),
            &held,
            "queue_blocked",
            "older hold",
        ),
        (
            json!([row("routne")]),
            &publishing,
            "queue_blocked",
            "Not in the landing queue · the report has no valid queue request",
        ),
        (
            twice,
            &publishing,
            "queue_blocked",
            "Not in the landing queue",
        ),
        (
            json!([fixture]),
            &publishing,
            "queue_blocked",
            "Not in the landing queue",
        ),
    ] {
        let shown = queued_report(evidence, snapshot);
        assert_eq!(shown["state"], state, "{shown}");
        assert!(
            shown["reason"].as_str().unwrap().contains(reason),
            "{shown}"
        );
    }
}

#[test]
fn home_and_look_count_conversations_beyond_twelve() {
    let mut w = Workspace::new();
    for i in 0..13 {
        w.apply(
            &format!("thread-{i}"),
            "commander",
            json!({"operation":"discuss","target":{"kind":"main"},"body":format!("Unworked commander request {i}"),"session":null}),
        );
        let home = w.show()["home"].clone();
        let shown = home["requests"].as_array().unwrap().len();
        assert_eq!(
            (shown, &home["requests_more"]),
            ((i + 1).min(12), &json!(i / 12))
        );
    }
    assert!(look(&w).contains("requests more 1"));
    w.stop();
}

#[path = "stopped_work.rs"]
mod stopped_work;
