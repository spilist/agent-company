use super::super::*;
use crate::success;
use std::process::Command;

fn main_pending(view: &Value) -> Vec<Value> {
    view["delivery"]["pending"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|p| p["session"] == "worker-c")
        .cloned()
        .collect()
}

#[test]
fn approximate_main_shows_pending_originals_reason_and_action_and_recovers_by_manual_reads() {
    let (w, stand, thread) = started(vec![pane("%1", "codex", "fixture-c", "idle", json!({"state_approx":true}))]);
    super::super::delivery_relief::main_and_worker(&w, &thread);
    let main_thread = w.apply(
        "main-intent",
        "commander",
        json!({"operation":"discuss","target":{"kind":"main"},"body":"Original instruction for main","session":null}),
    )["result"]["thread"]
        .as_str()
        .unwrap()
        .to_owned();
    w.apply(
        "main-correct",
        "commander",
        json!({"operation":"amend","thread":main_thread,"comment":"main-intent","body":"Corrected instruction for main"}),
    );
    let alert_at = "2026-12-19T21:00:00.000Z";
    let mut source = w.show()["comments"][0]["source"].clone();
    source["id"] = json!("controller-alert");
    source["timestamp"] = json!(alert_at);
    source["kind"] = json!("message");
    source["role"] = json!("assistant");
    source["origin"] = json!("ac.workspace");
    source["content"] = json!([{"type":"text","text":"Review request #966 and 3 hour stall warning"}]);
    source["record"] = json!({});
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    db.execute(
        "INSERT INTO workspace_comments(id,thread,actor,body,recorded_at,source,digest) VALUES (?1,?2,'controller',?3,?4,?5,'digest-alert')",
        rusqlite::params!["controller-alert", main_thread, "Review request #966 and 3 hour stall warning", alert_at, source.to_string()],
    ).unwrap();
    for index in 0..50 {
        let id = format!("queued-notice-{index:02}");
        let body = format!("Review request and stall warning {index:02} with its original text");
        let mut item = source.clone();
        item["id"] = json!(id);
        item["content"] = json!([{"type":"text","text":body}]);
        db.execute(
            "INSERT INTO workspace_comments(id,thread,actor,body,recorded_at,source,digest) VALUES (?1,?2,'controller',?3,?4,?5,?6)",
            rusqlite::params![id, main_thread, body, alert_at, item.to_string(), format!("digest-{index:02}")],
        ).unwrap();
    }
    let picked = w.apply(
        "pickup-b",
        "worker-b",
        json!({"operation":"take","task":thread,"expected":w.basis()}),
    );
    w.apply(
        "report-b",
        "worker-b",
        json!({"operation":"report","task":thread,"expected":w.basis(),"sortie":picked["result"]["key"],"summary":"Report while main is approximate.","evidence":[{"reference":"fixture","observation":"Observed."}]}),
    );
    let observation = until("approximate main receiver observation", || {
        let view = w.show();
        view["delivery"]["receivers"]
            .as_array()?
            .iter()
            .find(|r| r["session"] == "worker-c" && r["receiver"] == "approximate")
            .cloned()
    });
    assert!(observation["action"].as_str().unwrap().contains("Reopen"));
    let view = w.show();
    let pending = main_pending(&view);
    assert!(pending.len() >= 2, "{pending:?}");
    let messages: Vec<&Value> = pending
        .iter()
        .flat_map(|row| row["messages"].as_array().unwrap())
        .collect();
    assert_eq!(messages.len(), 53);
    let full_size = serde_json::to_vec(&view).unwrap().len();
    assert!(full_size < 2 * 1024 * 1024, "full show {full_size} bytes");
    for row in &pending {
        assert_eq!(row["count"].as_u64().unwrap() as usize, row["messages"].as_array().unwrap().len());
    }
    let corrected = messages.iter().find(|m| m["id"] == "main-intent").unwrap();
    let comment = view["comments"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == "main-intent")
        .unwrap();
    assert_eq!(corrected["body"], "Corrected instruction for main");
    assert_eq!(corrected["digest"], comment["amended"]["digest"]);
    assert_eq!(corrected["amended_at"], comment["amended"]["at"]);
    let alert = messages.iter().find(|m| m["id"] == "controller-alert").unwrap();
    assert_eq!(alert["actor"], "controller");
    assert_eq!(alert["body"], "Review request #966 and 3 hour stall warning");
    assert_eq!(alert["digest"], "digest-alert");
    let notice = messages.iter().find(|m| m["id"] == "report-b").unwrap();
    assert!(notice["body"].as_str().unwrap().starts_with("Report task:"));
    let waiting = view["main_brief"]["waiting_delivery"].as_array().unwrap();
    let waiting_count: u64 = waiting.iter().map(|row| row["count"].as_u64().unwrap()).sum();
    assert_eq!(waiting_count, messages.len() as u64);
    for row in waiting {
        assert_eq!(row["count"].as_u64().unwrap() as usize, row["messages"].as_array().unwrap().len());
    }
    let main_receiver = &view["main_brief"]["main_receiver"];
    assert_eq!(main_receiver["session"], "worker-c");
    assert_eq!(main_receiver["receiver"], "approximate");
    assert_eq!(main_receiver["action"], observation["action"]);
    let stalled = &view["home"]["stalled"]["main_receiver"];
    assert_eq!(stalled["pending"], waiting_count);
    assert_eq!(stalled["label"], observation["label"]);
    assert_eq!(stalled["action"], observation["action"]);
    let look = Command::new(env!("CARGO_BIN_EXE_ac"))
        .args(["workspace", "look", &w.endpoint])
        .arg(w.credential("commander"))
        .output()
        .unwrap();
    assert!(look.status.success(), "{}", String::from_utf8_lossy(&look.stderr));
    let board = String::from_utf8_lossy(&look.stdout);
    assert!(board.contains("stalled main receiver approximate pending"), "{board}");
    assert!(board.contains("Reopen this session exactly"), "{board}");
    assert!(stand.posts(200).is_empty(), "approximate main is never typed into");
    let token = std::fs::read_to_string(w.credential("commander")).unwrap();
    let mut response = ureq::get(format!("{}/api/state", w.endpoint))
        .header("Authorization", format!("Bearer {}", token.trim()))
        .header("AC-View", "board")
        .call()
        .unwrap();
    let board: Value = response.body_mut().read_json().unwrap();
    assert!(board["delivery"]["pending"].as_array().unwrap().iter().all(|p| p["messages"].is_null()));
    assert!(board["main_brief"]["waiting_delivery"].as_array().unwrap().iter().all(|row| row["messages"].is_null()));
    let board_receiver = &board["home"]["stalled"]["main_receiver"];
    assert_eq!(board_receiver["session"], "worker-c");
    assert_eq!(board_receiver["pending"], waiting_count);
    assert_eq!(board_receiver["action"], observation["action"]);
    let first = w.show_in_view("commander", "first");
    assert_eq!(first["home"]["stalled"]["main_receiver"]["action"], observation["action"]);
    let mut scoped_response = ureq::get(format!("{}/api/state", w.endpoint))
        .header("Authorization", format!("Bearer {}", token.trim()))
        .header("AC-View", "board")
        .header("AC-Refresh", "1")
        .header("AC-Scope", "other")
        .call()
        .unwrap();
    let scoped: Value = scoped_response.body_mut().read_json().unwrap();
    assert_eq!(scoped["scope"], "other");
    let scoped_receiver = &scoped["home"]["stalled"]["main_receiver"];
    assert_eq!(scoped_receiver["pending"], waiting_count, "{}", scoped["home"]);
    assert_eq!(scoped_receiver["action"], observation["action"]);

    let [narrowed, own] = ["worker-b", "worker-c"].map(|session| success(
        Command::new(env!("CARGO_BIN_EXE_ac"))
            .args(["workspace", "inbox", &w.endpoint])
            .arg(w.credential(session))
            .args([session, "0"])
            .output()
            .unwrap(),
    ));
    assert!(narrowed["main_brief"]["main_receiver"].is_null());
    let counts = |view: &Value| -> Vec<Value> {
        let rows = view["main_brief"]["waiting_delivery"].as_array().unwrap();
        rows.iter().map(|r| json!([r["session"], r["count"]])).collect()
    };
    assert_eq!(counts(&narrowed), counts(&view));
    let own_waiting = own["main_brief"]["waiting_delivery"].as_array().unwrap();
    assert!(own_waiting.iter().map(|row| &row["messages"]).eq(waiting.iter().map(|row| &row["messages"])));
    for row in narrowed["main_brief"]["waiting_delivery"].as_array().unwrap() {
        assert!(row["messages"].is_null(), "{row}");
    }
    let narrowed_pending = narrowed["delivery"]["pending"].as_array().unwrap();
    assert!(!narrowed_pending.is_empty());
    assert!(narrowed_pending.iter().all(|p| p["session"] == "worker-b"));
    assert!(narrowed_pending.iter().all(|p| p["messages"].is_array()));

    let original = comment["source"]["snapshot"].clone();
    w.apply(
        "ack-stale",
        "worker-c",
        json!({"operation":"acknowledge","thread":main_thread,"comment":"main-intent","digest":original}),
    );
    w.reject(
        "ack-unknown",
        "worker-c",
        json!({"operation":"acknowledge","thread":main_thread,"comment":"main-intent","digest":"0".repeat(64)}),
    );
    let stale = w.show();
    let stale_views = main_pending(&stale);
    let stale_messages: Vec<&Value> = stale_views
        .iter()
        .flat_map(|row| row["messages"].as_array().unwrap())
        .collect();
    assert!(stale_messages.iter().any(|m| m["id"] == "main-intent" && m["digest"] == corrected["digest"]));
    let pending_rows = main_pending(&view);
    let before = messages.len();
    let mut acked = 0usize;
    for row in &pending_rows {
        for message in row["messages"].as_array().unwrap() {
            if message["id"] == "main-intent" && message["digest"] == original {
                continue;
            }
            w.apply(
                &format!("ack-{}", message["id"].as_str().unwrap()),
                "worker-c",
                json!({"operation":"acknowledge","thread":row["thread"],"comment":message["id"],"digest":message["digest"]}),
            );
            acked += 1;
            if acked == 1 {
                let one = w.show();
                let after: usize = main_pending(&one)
                    .iter()
                    .map(|p| p["messages"].as_array().unwrap().len())
                    .sum();
                assert_eq!(after, before - 1);
                assert!(main_pending(&one).iter().flat_map(|p| p["messages"].as_array().unwrap()).all(|m| m["id"] != message["id"]));
            }
        }
    }
    let remaining = until("pending cleared after individual acknowledgements", || {
        let view = w.show();
        (main_pending(&view).is_empty() && stand.posts(200).is_empty()).then_some(view)
    });
    assert!(remaining["main_brief"]["waiting_delivery"].as_array().unwrap().is_empty());
    assert!(remaining["home"]["stalled"]["main_receiver"].is_null());
    for id in ["main-intent", "controller-alert", "report-b"] {
        assert!(remaining["comments"].as_array().unwrap().iter().any(|c| c["id"] == id));
    }
    stand.set(vec![pane("%1", "codex", "fixture-c", "idle", json!({}))]);
    w.apply(
        "after-recovery",
        "commander",
        json!({"operation":"comment","thread":main_thread,"body":"New instruction after recovery"}),
    );
    let post = stand.post(200, 0);
    assert!(post["text"].as_str().unwrap().contains("New instruction after recovery"));
    assert_eq!(post["expect_session_id"], "fixture-c");
    until("receiver ready after recovery", || {
        let view = w.show();
        view["delivery"]["receivers"]
            .as_array()?
            .iter()
            .find(|r| r["session"] == "worker-c" && r["receiver"] == "ready")
            .cloned()
    });
    let recovered = w.show();
    assert!(recovered["home"]["stalled"]["main_receiver"].is_null());
    assert!(main_pending(&recovered).is_empty());
}

#[test]
fn main_behind_a_confirmation_dialog_asks_a_person_while_plain_work_asks_nothing() {
    let dialog = || pane("%1", "claude", "fixture-c", "needs_you", json!({"pending_questions":1}));
    let (w, stand, thread) = started(vec![dialog()]);
    super::super::delivery_relief::main_and_worker(&w, &thread);
    w.apply(
        "main-intent",
        "commander",
        json!({"operation":"discuss","target":{"kind":"main"},"body":"Decide now","session":null}),
    );
    let stalled = until("a question at main reads as needing a person", || {
        let view = w.show();
        let found = &view["home"]["stalled"]["main_receiver"];
        (found["receiver"] == "question").then(|| found.clone())
    });
    assert!(stalled["pending"].as_u64().unwrap() >= 1);
    assert!(stalled["action"].as_str().unwrap().contains("question"));
    assert!(stand.posts(200).is_empty(), "nothing is typed into an open dialog");
    assert!(stand.posts(409).is_empty());

    stand.set(vec![pane("%1", "claude", "fixture-c", "working", json!({}))]);
    until("plain work to be observed", || {
        let view = w.show();
        view["delivery"]["receivers"]
            .as_array()?
            .iter()
            .find(|r| r["session"] == "worker-c" && r["receiver"] == "busy")
            .map(|_| ())
    });
    let view = w.show();
    assert!(view["home"]["stalled"]["main_receiver"].is_null());
    assert!(view["main_brief"]["main_receiver"]["blocked"] == false);
}

#[test]
fn a_refused_pending_message_blocks_a_ready_receiver_until_it_is_delivered() {
    let own = || pane("%1", "codex", OWN, "idle", json!({}));
    let (w, stand, _thread) = started(vec![own()]);
    stand.draft("human is typing");
    assert_ne!(stand.post(409, 0)["id"], stand.post(409, 1)["id"]);
    let blocked = until("the refusal to read as blocked", || {
        let seen = w.show()["delivery"]["receivers"][0].clone();
        (seen["blocked"] == true).then_some(seen)
    });
    assert_eq!(blocked["receiver"], "ready");
    assert!(blocked["action"].as_str().unwrap().contains("input box"));
    stand.draft("");
    stand.post(200, 0);
    let delivered = w.show()["delivery"]["receivers"][0].clone();
    assert_eq!(delivered["blocked"], false);
    assert_eq!(delivered["action"], "No action needed");
}
