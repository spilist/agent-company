use super::*;

fn without_messages(mut pending: Value) -> Value {
    for row in pending.as_array_mut().into_iter().flatten() {
        if let Some(object) = row.as_object_mut() {
            object.remove("messages");
        }
    }
    pending
}

use super::delivery_relief::{delivered, instruction, key, main_and_worker, receive};

#[test]
fn worker_progress_comments_stay_in_the_conversation_and_never_reach_a_pane() {
    let (w, stand, thread) = started(vec![pane("%1", "codex", OWN, "idle", json!({}))]);
    key(&w, "worker-a");
    receive(&w, &stand, 0, OWN);
    let notes = [("progress-one", "worker progress record"), ("progress-two", "a design is recorded here")];
    for (id, body) in notes {
        w.apply(id, "worker-a", json!({"operation":"comment","thread":thread,"body":body}));
    }
    delivered(&w, &stand, &[("worker-a", "request")]);
    let view = w.show();
    let comments = view["comments"].as_array().unwrap();
    for (id, body) in notes {
        assert!(comments.iter().any(|c| c["id"] == id && c["thread"] == thread && c["body"] == body));
    }
    instruction(&w, &stand, &thread, 1, OWN, "commander instruction");
    delivered(&w, &stand, &[("worker-a", "request"), ("worker-a", "instruction")]);
}

#[test]
fn progress_stays_in_history_across_assignment_and_return() {
    // selected_exactly covers the Boolean combinations. Exercise both SQL routes
    // with the backlog present before the successor's pane becomes available.
    let (w, stand, thread) = started(vec![]);
    main_and_worker(&w, &thread);
    say(&w, "worker-a", &thread, "predecessor-progress-record");
    stand.set(vec![pane("%1", "codex", "fixture-b", "idle", json!({}))]);
    let first = receive(&w, &stand, 0, "fixture-b");
    assert!(first["text"].as_str().unwrap().contains("> First line"));
    assert!(!first["text"].as_str().unwrap().contains("progress-record"));
    delivered(&w, &stand, &[("worker-b", "request")]);
    assert!(
        w.show()["comments"]
            .as_array()
            .unwrap()
            .iter()
            .any(|c| c["body"] == "predecessor-progress-record"),
        "the record stays readable in the conversation"
    );
    say(&w, "worker-b", &thread, "returned-progress-record");
    let t = w.show()["threads"][0].clone();
    w.apply(
        "return-main",
        "worker-c",
        json!({"operation":"return_thread","thread":thread,"generation":t["generation"],"session":"worker-b"}),
    );
    // Return starts a new route. Only the commander request waits for main.
    assert_eq!(
        without_messages(w.show()["delivery"]["pending"].clone()),
        json!([{"session":"worker-c","thread":thread,"count":1,"commander":["request"]}])
    );
    stand.set(vec![pane("%2", "codex", "fixture-c", "idle", json!({}))]);
    let returned = stand.post(200, 1);
    assert_eq!(returned["pane"], "%2");
    assert_eq!(returned["expect_session_id"], "fixture-c");
    assert!(returned["text"].as_str().unwrap().contains("> First line"));
    assert!(
        stand
            .posts(200)
            .iter()
            .all(|p| !p["text"].as_str().unwrap().contains("progress-record")),
        "returned worker progress is never typed to main"
    );
    assert_eq!(w.show()["delivery"]["pending"], json!([]));
    assert!(
        w.show()["comments"]
            .as_array()
            .unwrap()
            .iter()
            .any(|c| c["body"] == "returned-progress-record"),
        "the record stays readable in the conversation"
    );
}

#[test]
fn an_answer_to_the_current_main_question_types_but_a_non_main_question_does_not() {
    let (w, stand, thread) = started(vec![]);
    main_and_worker(&w, &thread);
    let asked = w.apply(
        "main-asks",
        "worker-c",
        json!({"operation":"question","thread":thread,"basis":w.show()["threads"][0]["basis"],"body":"Which boundary?","options":[],"respondent":"worker-b","affects":[],"supersedes":null}),
    )["result"]
        .clone();
    w.apply(
        "worker-answers",
        "worker-b",
        json!({"operation":"answer","thread":thread,"question":"main-asks","basis":asked["response_basis"],"body":"Whole first use"}),
    );
    let source = w.show()["comments"][0]["source"].clone();
    w.apply("worker-b-manage", "commander", json!({"operation":"grant","session":"worker-b","scope":{"kind":"target","key":format!("task:{thread}")},"capabilities":["manage"],"source":source,"reason":"Non-main asker fixture"}));
    let asked2 = w.apply(
        "other-asks",
        "worker-b",
        json!({"operation":"question","thread":thread,"basis":w.show()["threads"][0]["basis"],"body":"Other boundary?","options":[],"respondent":"worker-a","affects":[],"supersedes":null}),
    )["result"]
        .clone();
    w.apply(
        "main-answers-other",
        "worker-a",
        json!({"operation":"answer","thread":thread,"question":"other-asks","basis":asked2["response_basis"],"body":"Installation"}),
    );
    // Leave both panes out until the two answers are in history. The assigned worker
    // could otherwise receive the question before main receives the answer.
    stand.set(vec![pane("%1", "codex", "fixture-c", "idle", json!({}))]);
    let typed = receive(&w, &stand, 0, "fixture-c");
    assert_eq!(stand.posts(200).len(), 1, "one answer POST");
    assert_eq!(typed["expect_session_id"], "fixture-c");
    let text = typed["text"].as_str().unwrap();
    assert!(!text.contains("Installation"), "{text}");
    let quoted = text.lines().filter(|line| line.starts_with("> "));
    assert!(quoted.eq(["> Whole first use"]), "{text}");
    let view = w.show();
    let comments = view["comments"].as_array().unwrap();
    assert!(
        comments
            .iter()
            .any(|c| c["id"] == "main-answers-other" && c["body"] == "Installation")
    );
    // A claim removes messages from pending before the POST. Check both in one snapshot.
    let delivery = &view["delivery"];
    let backlog = |count| {
        json!([{
            "session": "worker-b", "thread": thread, "count": count, "commander": ["request"]
        }])
    };
    assert_eq!(without_messages(delivery["pending"].clone()), backlog(2));
    assert_eq!(delivery["attempts"].as_array().unwrap().len(), 1);
    let attempt = &delivery["attempts"][0];
    assert_eq!(attempt["id"], typed["id"]);
    assert_eq!(attempt["messages"].as_array().unwrap().len(), 1);
    assert_eq!(attempt["messages"][0]["id"], "worker-answers");

    // Pending names only commander messages. Acknowledge the question to catch
    // a stray answer taking its place without changing the count.
    w.read_message("worker-b", "main-asks", "Which boundary?");
    assert_eq!(without_messages(w.show()["delivery"]["pending"].clone()), backlog(1));
}
#[test]
fn a_wait_record_stays_visible_in_the_journal() {
    let (w, _stand, thread) = begun("codex", vec![]);
    key(&w, "worker-a");
    let source = w.show()["comments"][0]["source"].clone();
    w.apply(
        "grant-a-solo",
        "commander",
        json!({"operation":"grant","session":"worker-a","scope":{"kind":"target","key":format!("task:{thread}")},"capabilities":["work"],"source":source,"reason":"Fixture execution authority"}),
    );
    let picked = w.apply(
        "pickup",
        "worker-a",
        json!({"operation":"take","task":thread,"expected":w.basis()}),
    );
    w.apply(
        "wait-solo",
        "worker-a",
        json!({"operation":"wait","task":thread,"expected":w.basis(),"sortie":picked["result"]["key"],"reason":"Waiting for commander instruction","resume_when":"commander writes","uncertain":false}),
    );
    let task = w.show()["journal"]["tasks"][0]["reports"][0].clone();
    assert_eq!(
        task["outcome"], "waiting",
        "the wait record reaches main through show"
    );
    assert_eq!(task["summary"], "Waiting for commander instruction");
    assert_eq!(task["resume_when"], "commander writes");
}

#[test]
fn an_answer_reaches_main_while_the_worker_send_is_still_outstanding() {
    let (w, stand, thread) = started(vec![]);
    main_and_worker(&w, &thread);
    let asked = w.apply("ask-main", "worker-c", json!({
        "operation":"question","thread":thread,"basis":w.show()["threads"][0]["basis"],
        "body":"Which route?","respondent":"commander","options":[],"affects":[],"supersedes":null
    }))["result"].clone();
    let (listener, remote, slow) =
        Overlord::unreachable(vec![pane("%2", "codex", "fixture-b", "idle", json!({}))]);
    slow.holds(true);
    Overlord::run(listener, slow.clone());
    stand.set_peers(vec![json!({"name":"worker","url":remote})]);
    slow.asked();
    let start = Instant::now();
    w.apply(
        "answer-main",
        "commander",
        json!({
            "operation":"answer","thread":thread,"question":"ask-main",
            "basis":asked["response_basis"],"body":"Main route"
        }),
    );
    stand.set(vec![pane("%1", "codex", "fixture-c", "idle", json!({}))]);
    let typed = stand.post(200, 0);
    slow.holds(false);
    assert!(typed["text"].as_str().unwrap().contains("> Main route"));
    assert_eq!(typed["expect_session_id"], "fixture-c");
    let view = w.show();
    assert!(
        view["delivery"]["attempts"][0]["problem"].is_null(),
        "main must beat the worker's transport timeout"
    );
    stand.set(vec![pane(
        "%1",
        "codex",
        "fixture-c",
        "working",
        json!({"latest_request":typed["text"]}),
    )]);
    until("main received the decision", || seen(&w, 1).then_some(()));
    eprintln!(
        "decision observed with stalled worker in {:?}",
        start.elapsed()
    );
    assert!(start.elapsed() < Duration::from_secs(60));
}

#[test]
fn a_listener_lost_after_idle_before_the_post_leaves_input_pending_for_reconnect() {
    let (w, stand, _) = started(vec![]);
    let (listener, remote, peer) =
        Overlord::unreachable(vec![pane("%1", "codex", OWN, "idle", json!({}))]);
    let address = listener.local_addr().unwrap();
    stand.set_peers(vec![json!({"name":"peer","url":remote})]);
    listener.set_nonblocking(true).unwrap();
    let (stream, _) = until("the peer sessions read", || listener.accept().ok());
    // Closing alone leaves the port accepting while a child that another test thread is starting
    // still holds its copy of the socket; a connection made then is reset instead of refused.
    rustix::net::shutdown(&listener, rustix::net::Shutdown::Read).unwrap();
    drop(listener);
    peer.answer(stream);
    // The server's log keeps the refused send. The receiver's detail holds it only until the next
    // read of the lost host, about two seconds later, and a refused read alone proves no send.
    let log = w.directory.path().join("server.stderr");
    let first = until(
        "the result of the send after a successful idle read",
        || {
            let refused = std::fs::read_to_string(&log).unwrap_or_default()
                .contains(r#"reason="peer: overlord: connection refused"#);
            let delivery = w.show()["delivery"].clone();
            (refused || delivery["attempts"][0]["problem"].is_string()).then_some(delivery)
        },
    );
    assert_eq!(first["attempts"], json!([]), "{first}");
    assert_eq!(first["pending"][0]["commander"], json!(["request"]));
    assert!(
        w.show()["comments"][0]["acknowledged_by"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    Overlord::run(TcpListener::bind(address).unwrap(), peer.clone());
    let sent = peer.post(200, 0);
    assert_eq!(sent["expect_session_id"], OWN);
    peer.set(vec![pane(
        "%1",
        "codex",
        OWN,
        "working",
        json!({"latest_request":sent["text"]}),
    )]);
    until("input seen on reconnect", || seen(&w, 0).then_some(()));
    assert_eq!(peer.posts(200).len(), 1);
}
