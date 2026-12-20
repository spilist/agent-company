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
    let flow = &w.show()["home"]["flow"];
    assert_eq!(flow.to_string().matches("missing ac:queue").count(), 3);
    assert!(
        flow["summary"]
            .as_str()
            .unwrap()
            .contains("3 outside queue")
    );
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
    std::fs::write(root.join("seat.key"), format!("{token}\n")).unwrap();
    let view = seat_loop::held_after(&w, &stand, invalid_key, "slots_full");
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
    assert!(view["home"]["flow"].to_string().contains(&grounds));
    w.stop();
}

#[test]
fn flow_explains_waiting_worker_and_queue_freeze_in_look() {
    let w = Workspace::new();
    w.open();
    let task = "ws-request-task";
    let take = w.apply(
        "pick",
        "worker-a",
        json!({"operation":"take","task":task,"expected":w.basis()}),
    );
    let unknown = w.show()["home"]["flow"]["alerts"].to_string();
    assert!(
        unknown.contains("worker-a") && unknown.contains("assignment without machine record"),
        "{unknown}"
    );
    let ledger = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    ledger.execute("INSERT OR REPLACE INTO workspace_receivers(session,document) VALUES('worker-a',?1)",[json!({"session":"worker-a","receiver":"unmatched","detail":"","observed_at":take["result"]["recorded_at"]}).to_string()]).unwrap();
    assert!(
        w.show()["home"]["flow"]["alerts"]
            .to_string()
            .contains("pane closed")
    );
    w.apply("pause", "worker-a", json!({"operation":"wait","task":task,"expected":w.basis(),"sortie":take["result"]["key"],"reason":"Waiting for main","resume_when":"main releases the slot","uncertain":false}));
    w.apply("faults","worker-b",json!({"operation":"observe","valid_seconds":600,"readings":[
        {"subject":"red main","level":"attention","summary":"merges frozen"},
        {"subject":"Remote worker · peer","level":"attention","summary":"service PATH missing CLI · 403"}
    ]}));
    let db = rusqlite::Connection::open(w.store.join("worker-resume.sqlite")).unwrap();
    db.execute_batch("CREATE TABLE seat_state(key TEXT PRIMARY KEY,value TEXT); INSERT INTO seat_state VALUES('reason','restart limit reached · ws-ready-task');").unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_ac"))
        .args(["workspace", "look"])
        .arg(&w.endpoint)
        .arg(w.credential("commander"))
        .output()
        .unwrap();
    let lines = String::from_utf8(output.stdout).unwrap();
    for expected in [
        "0 ready · 1 waiting",
        "main releases the slot",
        "restart limit reached · ws-ready-task",
        "red main",
        "merges frozen",
        "PATH missing CLI · 403",
    ] {
        assert!(lines.contains(expected), "{expected} missing in {lines}");
    }
    assert!(!lines.contains("Waiting for main"), "{lines}");
}

#[test]
fn flow_uses_active_reservation_not_older_blocked_report() {
    let mut w = Workspace::empty();
    w.start();
    let mut source = None;
    let mut tasks = Vec::new();
    for (i, title) in [(1, "Older blocked"), (2, "Newer publishing")] {
        let opened = w.apply(&format!("flow-open-{i}"), "commander", json!({"operation":"open","title":title,"body":"Queue case","requirements":"Report","consumer":"commander","session":null}));
        if source.is_none() {
            source = Some(w.show()["comments"][0]["source"].clone());
        }
        let task = opened["result"]["object"].as_str().unwrap().to_owned();
        let worker = format!("flow-worker-{i}");
        w.apply(&format!("flow-register-{i}"), "commander", json!({"operation":"register","session":worker,"engine":"claude","provider_session":worker,"label":worker}));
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
        w.apply(&format!("flow-grant-{i}"), "commander", json!({"operation":"grant","session":worker,"scope":{"kind":"company"},"capabilities":["work"],"source":source.clone().unwrap(),"reason":"Queue fixture"}));
        let take = w.apply(
            &format!("flow-take-{i}"),
            &worker,
            json!({"operation":"take","task":task,"expected":w.basis_for(&task)}),
        );
        w.apply(&format!("flow-report-{i}"), &worker, json!({"operation":"report","task":task,"expected":w.basis_for(&task),"sortie":take["result"]["key"],"summary":"Done","commit":"a".repeat(40),"gate":{"status":"pass","observation":"fixture"},"evidence":[{"reference":"ac:queue","observation":"routine"}]}));
        tasks.push(task);
    }
    w.stop();
    let root = w.directory.path();
    std::fs::write(root.join("builtin-landing"), "").unwrap();
    std::fs::write(root.join("serial-queue"), "").unwrap();
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    db.execute_batch("CREATE TABLE IF NOT EXISTS landing_progress(task TEXT PRIMARY KEY,report TEXT,status TEXT); CREATE TABLE IF NOT EXISTS landing_checks(report TEXT PRIMARY KEY,snapshot TEXT);").unwrap();
    for (i, task) in tasks.iter().enumerate() {
        let report: String = db
            .query_row(
                "SELECT json_extract(document,'$.latest_report') FROM tasks WHERE id=?1",
                [task],
                |r| r.get(0),
            )
            .unwrap();
        db.execute(
            "INSERT OR REPLACE INTO landing_progress VALUES(?1,?2,?3)",
            rusqlite::params![task, report, if i == 0 { "retry" } else { "active" }],
        )
        .unwrap();
        let snapshot = if i == 0 {
            json!({"blocked":"older hold"})
        } else {
            json!({"publishing":true})
        };
        db.execute(
            "INSERT OR REPLACE INTO landing_checks VALUES(?1,?2)",
            rusqlite::params![report, snapshot.to_string()],
        )
        .unwrap();
    }
    w.start();
    let flow = w.show()["home"]["flow"].clone();
    assert!(
        flow["queue"].as_str().unwrap().contains("Newer publishing"),
        "{flow}"
    );
    assert!(
        flow["queue"].as_str().unwrap().contains("publishing"),
        "{flow}"
    );
    assert!(flow["alerts"].to_string().contains("older hold"), "{flow}");
    db.execute(
        "UPDATE landing_progress SET status='active' WHERE task=?1",
        [&tasks[0]],
    )
    .unwrap();
    db.execute("UPDATE landing_checks SET snapshot='{}' WHERE report=(SELECT report FROM landing_progress WHERE task=?1)", [&tasks[0]]).unwrap();
    let flow = w.show()["home"]["flow"].clone();
    assert!(
        flow["queue"].as_str().unwrap().contains("Newer publishing"),
        "{flow}"
    );
    db.execute(
        "UPDATE landing_progress SET status='retry' WHERE task=?1",
        [&tasks[0]],
    )
    .unwrap();
    db.execute("UPDATE landing_checks SET snapshot='{}' WHERE report=(SELECT report FROM landing_progress WHERE task=?1)", [&tasks[1]]).unwrap();
    let flow = w.show()["home"]["flow"].clone();
    assert!(
        flow["queue"].as_str().unwrap().contains("Newer publishing"),
        "{flow}"
    );
    assert!(
        !flow["queue"].as_str().unwrap().contains("· publishing ·"),
        "{flow}"
    );
    db.execute(
        "UPDATE landing_progress SET status='retry' WHERE task=?1",
        [&tasks[1]],
    )
    .unwrap();
    let flow = w.show()["home"]["flow"].clone();
    assert!(
        !flow["queue"].as_str().unwrap().contains("Newer publishing"),
        "{flow}"
    );
    w.stop();
}

#[test]
fn flow_waiting_worker_uses_routed_session_and_resume_condition() {
    let mut w = Workspace::new();
    w.open();
    let task = "ws-request-task";
    let take = w.apply(
        "pick",
        "worker-a",
        json!({"operation":"take","task":task,"expected":w.basis()}),
    );
    w.apply(
        "waiting",
        "worker-a",
        json!({"operation":"wait","task":task,"expected":w.basis(),"sortie":take["result"]["key"],"reason":"Report summary differs","resume_when":"Explicit resume condition differs","uncertain":false}),
    );
    let flow = w.show()["home"]["flow"].clone();
    let rendered = flow.to_string();
    assert!(rendered.contains("worker-a"), "{flow}");
    assert!(
        rendered.contains("Explicit resume condition differs"),
        "{flow}"
    );
    assert!(!rendered.contains("Report summary differs"), "{flow}");
    assert!(!rendered.contains("main · resume"), "{flow}");
    w.stop();
}

#[test]
fn flow_reports_hidden_conversations_beyond_twelve() {
    let mut w = Workspace::new();
    for i in 0..12 {
        w.apply(
            &format!("thread-{i}"),
            "commander",
            json!({"operation":"discuss","target":{"kind":"main"},"body":format!("Unworked commander request {i}"),"session":null}),
        );
    }
    let flow = w.show()["home"]["flow"].clone();
    assert_eq!(flow["requests"].as_array().unwrap().len(), 12, "{flow}");
    assert_eq!(flow["requests_more"], 0, "{flow}");
    w.apply(
        "thread-extra",
        "commander",
        json!({"operation":"discuss","target":{"kind":"main"},"body":"Unworked commander request extra","session":null}),
    );
    let flow = w.show()["home"]["flow"].clone();
    assert_eq!(flow["requests"].as_array().unwrap().len(), 12, "{flow}");
    assert_eq!(flow["requests_more"], 1, "{flow}");
    assert!(
        flow["summary"]
            .as_str()
            .unwrap()
            .contains("Commander threads to check 13"),
        "{flow}"
    );
    let output = Command::new(env!("CARGO_BIN_EXE_ac"))
        .args(["workspace", "look"])
        .arg(&w.endpoint)
        .arg(w.credential("commander"))
        .output()
        .unwrap();
    let lines = String::from_utf8(output.stdout).unwrap();
    assert!(lines.contains("requests more 1"), "{lines}");
    w.stop();
}

fn flow_of_passing_report(evidence: serde_json::Value) -> serde_json::Value {
    let w = Workspace::new();
    w.open();
    let task = "ws-request-task";
    let take = w.apply(
        "pick",
        "worker-a",
        json!({"operation":"take","task":task,"expected":w.basis()}),
    );
    let reported = w.apply(
        "deliver",
        "worker-a",
        json!({"operation":"report","task":task,"expected":w.basis(),"sortie":take["result"]["key"],"summary":"Done","commit":"b".repeat(40),"evidence":evidence,"gate":{"status":"pass","observation":"cargo xtask verify passed"}}),
    );
    assert!(reported["error"].is_null(), "{reported}");
    w.show()["home"]["flow"].clone()
}

#[test]
fn flow_shows_a_passing_report_whose_queue_row_the_queue_refuses() {
    let row = |mode: &str| json!({"reference":"ac:queue","observation":mode});
    for (name, evidence) in [
        ("typo", json!([row("routne")])),
        ("duplicate", json!([row("routine"), row("routine")])),
        (
            "missing",
            json!([{"reference":"fixture","observation":"x"}]),
        ),
    ] {
        let flow = flow_of_passing_report(evidence);
        let text = flow.to_string();
        assert!(text.contains("outside queue"), "{name}: {text}");
        assert!(
            flow["summary"]
                .as_str()
                .unwrap()
                .contains("1 outside queue"),
            "{name}: {text}"
        );
    }
    let typo = flow_of_passing_report(json!([row("routne")])).to_string();
    assert!(typo.contains("invalid ac:queue row"), "{typo}");
    for mode in ["routine", "decision"] {
        let flow = flow_of_passing_report(json!([row(mode)])).to_string();
        assert!(!flow.contains("outside queue"), "{mode}: {flow}");
    }
}
