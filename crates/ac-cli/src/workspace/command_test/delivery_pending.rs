use super::super::*;

#[test]
fn approximate_main_shows_pending_originals_reason_and_action_and_recovers_by_manual_reads() {
    let (w, stand, thread) = started(vec![pane("%1", "codex", "fixture-c", "idle", json!({"state_approx":true}))]);
    super::super::main_and_worker(&w, &thread);
    let intent = w.apply(
        "main-intent",
        "commander",
        json!({"operation":"discuss","target":{"kind":"main"},"body":"Original instruction for main","session":null}),
    );
    let main_thread = intent["result"]["thread"].as_str().unwrap();
    let correction = crate::fixture::amend(main_thread, "main-intent", "Corrected instruction for main");
    w.apply("main-correct", "commander", correction);
    let alert_at = "2026-12-19T21:00:00.000Z";
    let mut source = w.show()["comments"][0]["source"].clone();
    source["timestamp"] = json!(alert_at);
    source["kind"] = json!("message");
    source["role"] = json!("assistant");
    source["origin"] = json!("ac.workspace");
    source["record"] = json!({});
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    let mut notify = |id: &str, body: &str, digest: &str| {
        source["id"] = json!(id);
        source["content"] = json!([{"type":"text","text":body}]);
        db.execute(
            "INSERT INTO workspace_comments(id,thread,actor,body,recorded_at,source,digest) VALUES (?1,?2,'controller',?3,?4,?5,?6)",
            rusqlite::params![id, main_thread, body, alert_at, source.to_string(), digest],
        ).unwrap();
    };
    notify("controller-alert", "Review request #966 and 3 hour stall warning", "digest-alert");
    for index in 0..50 {
        let body = format!("Review request and stall warning {index:02} with its original text");
        notify(&format!("queued-notice-{index:02}"), &body, &format!("digest-{index:02}"));
    }
    let picked = crate::next_result::take(&w, "pickup-b", "worker-b", &thread);
    w.apply(
        "report-b",
        "worker-b",
        json!({"operation":"report","task":thread,"expected":w.basis(),"sortie":picked["result"]["key"],"summary":"Report while main is approximate.","evidence":[{"reference":"fixture","observation":"Observed."}]}),
    );
    let observation = wait_receiver(&w, "worker-c", "approximate", None);
    assert!(observation["action"].as_str().unwrap().contains("Reopen"));
    let view = w.show();
    let pending: Vec<_> = main_pending(&view).collect();
    assert!(pending.len() >= 2, "{pending:?}");
    let originals: Vec<_> = main_messages(&view).collect();
    assert_eq!(originals.len(), 53);
    let full_size = serde_json::to_vec(&view).unwrap().len();
    assert!(full_size < 2 * 1024 * 1024, "full show {full_size} bytes");
    let corrected = originals.iter().find(|m| m["id"] == "main-intent").unwrap();
    let comment = crate::conversation::found(&view, "comments", "id", "main-intent");
    assert_eq!(corrected["body"], "Corrected instruction for main");
    assert_eq!(corrected["digest"], comment["amended"]["digest"]);
    assert_eq!(corrected["amended_at"], comment["amended"]["at"]);
    let alert = originals.iter().find(|m| m["id"] == "controller-alert").unwrap();
    assert_eq!(alert["actor"], "controller");
    assert_eq!(alert["body"], "Review request #966 and 3 hour stall warning");
    assert_eq!(alert["digest"], "digest-alert");
    let notice = originals.iter().find(|m| m["id"] == "report-b").unwrap();
    assert!(notice["body"].as_str().unwrap().starts_with("Report task:"));
    let waiting = view["main_brief"]["waiting_delivery"].as_array().unwrap();
    let waiting_count: u64 = waiting.iter().map(|row| row["count"].as_u64().unwrap()).sum();
    assert_eq!(waiting_count, originals.len() as u64);
    for row in waiting.iter().chain(pending.iter().copied()) {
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
    let board = crate::next_result::look(&w);
    assert!(board.contains("stalled main receiver approximate pending"), "{board}");
    assert!(board.contains("Reopen this session exactly"), "{board}");
    assert!(stand.posts(200).is_empty(), "approximate main is never typed into");
    let board = w.show_in_view("commander", "board");
    assert!(board["delivery"]["pending"].as_array().unwrap().iter().all(|p| p["messages"].is_null()));
    assert!(board["main_brief"]["waiting_delivery"].as_array().unwrap().iter().all(|row| row["messages"].is_null()));
    let board_receiver = &board["home"]["stalled"]["main_receiver"];
    assert_eq!(board_receiver["session"], "worker-c");
    assert_eq!(board_receiver["pending"], waiting_count);
    assert_eq!(board_receiver["action"], observation["action"]);
    let first = w.show_in_view("commander", "first");
    assert_eq!(first["home"]["stalled"]["main_receiver"]["action"], observation["action"]);
    let headers = [("AC-View", "board"), ("AC-Refresh", "1"), ("AC-Scope", "other")];
    let scoped = w.read("commander", "state", &headers);
    assert_eq!(scoped["scope"], "other");
    let scoped_receiver = &scoped["home"]["stalled"]["main_receiver"];
    assert_eq!(scoped_receiver["pending"], waiting_count, "{}", scoped["home"]);
    assert_eq!(scoped_receiver["action"], observation["action"]);
    let own = crate::conversation::inbox(&w, "worker-c");
    assert_eq!(own["main_brief"]["waiting_delivery"], view["main_brief"]["waiting_delivery"]);
    let read = |digest: &Value| {
        json!({"operation":"acknowledge","thread":main_thread,"comment":"main-intent","digest":digest})
    };
    w.apply("ack-stale", "worker-c", read(&comment["source"]["snapshot"]));
    w.reject("ack-unknown", "worker-c", read(&json!("0".repeat(64))));
    let stale = w.show();
    assert!(main_messages(&stale).any(|m| m["id"] == "main-intent" && m["digest"] == corrected["digest"]));
    let ids = |view: &Value| main_messages(view).map(|m| m["id"].clone()).collect::<Vec<_>>();
    let mut left = ids(&view);
    for row in pending {
        for message in row["messages"].as_array().unwrap() {
            w.apply(
                &format!("ack-{}", message["id"].as_str().unwrap()),
                "worker-c",
                json!({"operation":"acknowledge","thread":row["thread"],"comment":message["id"],"digest":message["digest"]}),
            );
            if left.len() == originals.len() {
                left.retain(|id| *id != message["id"]);
                assert_eq!(ids(&w.show()), left);
            }
        }
    }
    let remaining = until("pending cleared after individual acknowledgements", || {
        let view = w.show();
        let clear = main_pending(&view).next().is_none();
        (clear && stand.posts(200).is_empty()).then_some(view)
    });
    assert!(remaining["main_brief"]["waiting_delivery"].as_array().unwrap().is_empty());
    assert!(remaining["home"]["stalled"]["main_receiver"].is_null());
    for id in ["main-intent", "controller-alert", "report-b"] {
        assert!(remaining["comments"].as_array().unwrap().iter().any(|c| c["id"] == id));
    }
    w.apply(
        "after-recovery",
        "commander",
        json!({"operation":"comment","thread":main_thread,"body":"New instruction after recovery"}),
    );
    stand.set(vec![pane("%1", "codex", "fixture-c", "idle", json!({}))]);
    let post = stand.post(200, 0);
    assert!(post["text"].as_str().unwrap().contains("New instruction after recovery"));
    assert_eq!(post["expect_session_id"], "fixture-c");
    wait_receiver(&w, "worker-c", "ready", None);
    let recovered = w.show();
    assert!(recovered["home"]["stalled"]["main_receiver"].is_null());
    assert!(main_pending(&recovered).next().is_none());

    stand.set(vec![pane("%1", "codex", "fixture-c", "needs_you", json!({"pending_questions":1}))]);
    say(&w, "commander", main_thread, "Decide-now");
    wait_receiver(&w, "worker-c", "question", None);
    let stalled = w.show()["home"]["stalled"]["main_receiver"].clone();
    assert_eq!(stalled["receiver"], "question");
    assert_eq!(stalled["pending"], 1);
    assert!(stalled["action"].as_str().unwrap().contains("question"));
    stand.set(vec![pane("%1", "codex", "fixture-c", "working", json!({}))]);
    wait_receiver(&w, "worker-c", "busy", None);
    let busy = w.show();
    assert_eq!(busy["main_brief"]["main_receiver"]["receiver"], "busy");
    assert!(busy["home"]["stalled"]["main_receiver"].is_null());
    assert_eq!(busy["main_brief"]["main_receiver"]["blocked"], false);
    assert_eq!(stand.posts(200).len(), 1, "nothing is typed into a dialog or plain work");
    assert!(stand.posts(409).is_empty());
}
