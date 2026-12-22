use super::Workspace;
use super::delivery::Overlord;
use super::delivery::worker::{AGENT, STARTER, register_starter};
use super::seat_loop;
use serde_json::json;
use std::os::unix::fs::PermissionsExt;
use std::process::Command;

#[test]
fn landing_ready_reports_block_starts_at_the_tick() {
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
    register_starter(&w);
    let mut source: Option<serde_json::Value> = None;
    for i in 1..=3 {
        let opened = w.apply(
            &format!("request-{i}"),
            "commander",
            json!({"operation":"open","title":format!("Land {i}"),"body":"Take it.","requirements":"Reports.","consumer":"commander","session":null}),
        );
        if source.is_none() {
            source = Some(w.show()["comments"][0]["source"].clone());
        }
        let task = opened["result"]["object"].as_str().unwrap();
        let worker = format!("land-{i}");
        w.apply(
            &format!("register-{i}"),
            "commander",
            json!({"operation":"register","session":worker,"engine":"claude","provider_session":format!("land-{i}"),"label":worker}),
        );
        assert!(
            Command::new(env!("CARGO_BIN_EXE_ac"))
                .args(["workspace", "key"])
                .arg(&w.store)
                .arg(&worker)
                .output()
                .unwrap()
                .status
                .success()
        );
        w.apply(
            &format!("grant-{i}"),
            "commander",
            json!({"operation":"grant","session":worker,"scope":{"kind":"company"},"capabilities":["work"],"source":source.clone().unwrap(),"reason":"Landing fixture"}),
        );
        let taken = w.apply(
            &format!("take-{i}"),
            worker.as_str(),
            json!({"operation":"take","task":task,"expected":w.basis_for(task)}),
        );
        let sortie = &taken["result"]["key"];
        w.apply(
            &format!("report-{i}"),
            worker.as_str(),
            json!({"operation":"report","task":task,"expected":w.basis_for(task),"sortie":sortie,"summary":format!("Landed {i}"),"commit":"a".repeat(40),"evidence":[{"reference":"fixture","observation":"Reported"}]}),
        );
    }
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    db.execute_batch("CREATE TABLE landing_checks(report TEXT PRIMARY KEY,snapshot TEXT);
        CREATE TABLE landing_progress(task TEXT PRIMARY KEY, report TEXT, status TEXT);
        CREATE TABLE landing_install_fence(task TEXT,report TEXT);
        INSERT INTO landing_progress SELECT id,json_extract(document,'$.latest_report'),'active' FROM tasks;
        INSERT INTO landing_checks SELECT report,'{\"ready\":true}' FROM landing_progress;").unwrap();
    assert_eq!(
        db.changes(),
        3,
        "exactly three reports ready before the tick"
    );
    w.apply(
        "request-4",
        "commander",
        json!({"operation":"open","title":"Fresh","body":"Take it.","requirements":"Reports.","consumer":"commander","session":null}),
    );
    seat_loop::bind_main(&w, source.unwrap());
    assert!(w.show()["seat"]["reason"].is_null());
    seat_loop::enable(&w);
    seat_loop::held_after(&w, &stand, "", "landing");
    w.stop();
}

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
    assert_eq!(w.show()["seat"]["failing"], true);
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

#[test]
fn home_explains_a_held_task_with_the_recorded_reason() {
    let w = Workspace::new();
    w.open();
    let task = "ws-request-task";
    w.apply(
        "hold",
        "commander",
        json!({"operation":"hold","thread":task,"seconds":600,"reason":"Wait for the gate"}),
    );
    let row = blocked(&w, task);
    assert_eq!(row["state"], "on_hold");
    assert_eq!(row["reason"], "Wait for the gate · commander");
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
    for marker in ["builtin-landing", "serial-queue"] {
        std::fs::write(w.directory.path().join(marker), "").unwrap();
    }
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
