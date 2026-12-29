use super::*;

fn waiting(w: &Workspace) -> Vec<String> {
    let pending = w.show()["delivery"]["pending"].clone();
    let rows = pending.as_array().unwrap().iter().filter(|row| row["session"] == "worker-c");
    rows.flat_map(|row| row["messages"].as_array().unwrap().clone())
        .map(|message| message["id"].as_str().unwrap().to_owned())
        .collect()
}

#[test]
fn a_report_is_typed_only_while_its_task_waits_on_it() {
    let (mut w, stand, thread, sortie) = taken_by_b();
    stand.set(vec![]);
    w.apply("report-b", "worker-b", json!({"operation":"report","task":thread,"expected":w.basis_for(&thread),"sortie":sortie,"summary":"Ready to judge.","evidence":[{"reference":"fixture","observation":"Checked."}]}));
    assert_eq!(waiting(&w), ["report-b"], "only the newest one waits");
    w.apply("accept","commander",json!({"operation":"assess","task":thread,"expected":w.basis_for(&thread),"report":"ws-report-b","verdict":"accept","summary":"Judged.","evidence":[{"reference":"fixture","observation":"Counterexample: Lost input.\nRuled out by checking input."}]}));
    assert_eq!(waiting(&w), [""; 0]);
    say(&w, "worker-c", &thread, "kept-for-the-absent-worker");
    stand.set(vec![pane("%1", "codex", "fixture-c", "idle", json!({}))]);
    let ended = "The session ended; its selected messages were not delivered";
    let observed = wait_receiver(&w, "worker-b", "unmatched", Some(ended));
    assert_eq!(stand.posts(200).len(), 1, "only the worker's opening was typed");
    let retirement = w.show();
    assert_eq!(retirement["comments"].as_array().unwrap().iter().find(|c| c["id"] == "report-b").unwrap()["acknowledged_by"], json!([]), "accepted report records no read");
    w.stop();
    w.start();
    std::thread::sleep(std::time::Duration::from_millis(500));
    let seen = stand.0.lock().unwrap().observations;
    std::thread::sleep(std::time::Duration::from_secs(3));
    assert_eq!(stand.0.lock().unwrap().observations, seen, "ended session is not probed again after restart");
    assert_eq!(wait_receiver(&w, "worker-b", "unmatched", Some(ended)), observed, "ended session records its missed messages once across restart");
    assert!(observed["missed"].as_array().unwrap().iter().any(|m| m["id"] == "kept-for-the-absent-worker"));
    sql(&w, "UPDATE workspace_deliveries SET seen_at=NULL WHERE session='worker-b';");
    w.stop();
    w.start();
    std::thread::sleep(std::time::Duration::from_millis(500));
    let seen = stand.0.lock().unwrap().observations;
    std::thread::sleep(std::time::Duration::from_secs(3));
    assert!(stand.0.lock().unwrap().observations > seen, "an unseen attempt is still watched after restart");
    assert_eq!(stand.posts(200).len(), 1, "watching an unseen attempt types nothing again");
    sql(&w, "UPDATE workspace_deliveries SET seen_at='now' WHERE session='worker-b' AND seen_at IS NULL;");
    let (listener, remote_base, remote) = Overlord::unreachable(vec![pane("%1", "codex", "fixture-b", "idle", json!({}))]);
    Overlord::run(listener, remote.clone());
    stand.set_peers(vec![json!({"name": 1, "url": remote_base})]);
    say(&w, "worker-c", &thread, "late-for-the-absent-worker");
    w.apply("amend-d","worker-b",json!({"operation":"amend","thread":thread,"comment":"report-b","body":"Corrected."}));
    let typed = receive(&w, &stand, 1, "fixture-c");
    assert!(typed["text"].as_str().unwrap().contains("> Corrected."), "local delivery continues while the roster is unreadable");
    let incomplete = wait_receiver(&w, "worker-b", "unanswered", None);
    assert!(incomplete["missed"].is_null() && incomplete["detail"].as_str().unwrap().starts_with("overlord roster:"), "incomplete roster keeps B unanswered with its error and records no missed");
    let undelivered = w.show();
    assert!(undelivered["comments"].as_array().unwrap().iter().filter(|c| c["id"] == "kept-for-the-absent-worker" || c["id"] == "late-for-the-absent-worker").all(|c| c["acknowledged_by"] == json!([])), "no reader is written while delivery is unknown");
    stand.set_peers(vec![json!({"name": "remote", "url": remote_base})]);
    let sent = remote.post(200, 0);
    let text = sent["text"].as_str().unwrap();
    assert!(text.contains("kept-for-the-absent-worker") && text.contains("late-for-the-absent-worker"));
    assert_eq!(remote.posts(200).len(), 1, "recovered delivery is typed once");
    let after = w.show();
    assert!(after["comments"].as_array().unwrap().iter().filter(|c| c["id"] == "kept-for-the-absent-worker" || c["id"] == "late-for-the-absent-worker").all(|c| c["acknowledged_by"] == json!(["worker-b"])), "delivery after recovery names worker-b, not main");

    let race_return = |next: &str, extra: Option<&str>| {
        sql(&w, EXPIRE);
        let (listener, race_base, race) = Overlord::unreachable(vec![]);
        listener.set_nonblocking(true).unwrap();
        stand.set_peers(vec![json!({"name":"other","url":race_base})]);
        stand.set(vec![pane("%1", "codex", "fixture-c", "idle", json!({}))]);
        say(&w, "worker-c", &thread, next);
        let (socket, _) = until("peer accepts", || listener.accept().ok());
        stand.set(vec![pane("%1", "codex", "fixture-c", "idle", json!({})), pane("%2", "codex", "fixture-b", "idle", json!({}))]);
        if let Some(extra) = extra {
            say(&w, "worker-c", &thread, extra);
        }
        socket.set_nonblocking(false).unwrap();
        race.answer(socket);
        listener.set_nonblocking(false).unwrap();
        Overlord::run(listener, race);
        std::thread::sleep(std::time::Duration::from_secs(3));
        stand.posts(200)
    };
    let posts = race_return("before-return", Some("AFTER-return"));
    assert_eq!(posts.len(), 3, "stale absence must not consume fresh input");
    assert_eq!(posts[2]["expect_session_id"], "fixture-b");
    let text = posts[2]["text"].as_str().unwrap();
    assert!(text.contains("before-return") && text.contains("AFTER-return"), "{text}");
    let fresh = w.show();
    for id in ["before-return", "AFTER-return"] {
        assert_eq!(fresh["comments"].as_array().unwrap().iter().find(|c| c["id"] == id).unwrap()["acknowledged_by"], json!(["worker-b"]));
    }
    let posts = race_return("pane-returns", None);
    assert_eq!(posts.len(), 4, "pane return during host read is not missed");
    assert_eq!(posts[3]["expect_session_id"], "fixture-b");
    assert!(posts[3]["text"].as_str().unwrap().contains("pane-returns"));
    let after = w.show();
    assert_eq!(after["comments"].as_array().unwrap().iter().find(|c| c["id"] == "pane-returns").unwrap()["acknowledged_by"], json!(["worker-b"]));
}
