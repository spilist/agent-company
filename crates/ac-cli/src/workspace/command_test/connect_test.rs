use super::*;
use crate::{conversation::{found, thread as route}, fixture::{amend, claude_answered, import_claude_named, claude_queued, claude_spoken, claude_typed}};

const HAND: &str = "thread-by-hand";

fn post(w: &Workspace, actor: &str, path: &str, body: Value) -> (u16, Value) {
    let (url, key) = (format!("{}/api/{path}", w.endpoint), w.authorization(actor));
    let mut response = w.http.post(url).header("Authorization", key).send_json(body).unwrap();
    (response.status().as_u16(), response.body_mut().read_json().unwrap())
}

fn connect(w: &Workspace, key: &str, thread: &str, provider: &str) -> (u16, Value) {
    post(w, "commander", "connect", json!({"key":key,"thread":thread,"pane":"%1","provider_session":provider}))
}

fn leave(w: &Workspace, key: &str, id: &str) {
    let at = route(w, id);
    w.apply(key, "commander", json!({"operation":"return_thread","thread":id,"generation":at["generation"],"session":at["session"]}));
}

fn now() -> String {
    std::thread::sleep(Duration::from_millis(5));
    let at = claude_spoken(0);
    std::thread::sleep(Duration::from_millis(5));
    at
}

fn typed(text: &str) -> Value { let at = now(); claude_typed(HAND, &format!("typed-{at}"), &at, text) }
fn answered(text: &str) -> Value { let at = now(); claude_answered(HAND, &format!("said-{at}"), &at, "end_turn", text) }
fn queued(text: &str) -> Value { let at = now(); claude_queued(HAND, &format!("queued-{at}"), &at, text) }
fn import(w: &Workspace, rows: &[Value]) { import_claude_named(w, "hand.jsonl", rows); }

fn bodies(w: &Workspace, thread: &str) -> Vec<String> {
    let view = w.show();
    let comments = view["comments"].as_array().unwrap().iter().filter(|one| one["thread"] == thread);
    comments.map(|one| one["body"].as_str().unwrap().to_owned()).collect()
}

fn copied(w: &Workspace, thread: &str, last: &str) {
    until(last, || bodies(w, thread).contains(&last.to_owned()).then_some(()));
}

fn page(w: &Workspace, thread: &str, body: &str) {
    w.apply(&body.replace(' ', "-"), "commander", json!({"operation":"comment","thread":thread,"body":body}));
}

fn talk(w: &Workspace, body: &str) -> String {
    let command = json!({"operation":"discuss","target":{"kind":"main"},"body":body,"session":null});
    w.apply(&body.replace(' ', "-"), "commander", command)["result"]["thread"].as_str().unwrap().to_owned()
}

fn hand_opened() -> (Workspace, Overlord) {
    let mut w = Workspace::empty();
    let can = json!({"delivery":"typed","cwd":"/work/board"});
    let stand = Overlord::start(&w, vec![
        pane("%1", "claude", HAND, "idle", can.clone()),
        pane("%2", "codex", "thread-shared", "idle", json!({"delivery":"typed","state_approx":true})),
        pane("%3", "agy", "thread-agy", "idle", json!({"delivery":"none"})),
        pane("%4", "claude", "thread-main", "working", can),
        pane("%5", "shell", "", "idle", json!({"session_id":null})),
    ]);
    w.start();
    w.apply("main", "commander", json!({"operation":"register","session":"main","engine":"claude","provider_session":"thread-main","label":"main"}));
    talk(&w, "Seed");
    w.issue_key("main");
    install_main(&w, "main", "commission", "bind");
    (w, stand)
}

fn assign(w: &Workspace, thread: &str, session: &str) -> Value {
    json!({"operation":"assign","thread":thread,"generation":route(w, thread)["generation"],"expected":null,"session":session,"reason":"Not the connect action"})
}

fn sent(stand: &Overlord, text: &str) -> String {
    let post = until(text, || stand.posts(200).into_iter().find(|post| post["text"].as_str().unwrap().contains(text)));
    assert_eq!((&post["pane"], &post["expect_session_id"]), (&json!("%1"), &json!(HAND)));
    stand.set(vec![pane("%1", "claude", HAND, "idle", json!({"delivery":"typed","latest_request":post["text"]}))]);
    post["text"].as_str().unwrap().to_owned()
}

fn pending_for(w: &Workspace, thread: &str) -> Value {
    w.show()["delivery"]["pending"].as_array().unwrap().iter()
        .find(|row| row["thread"] == thread && row["session"] == "main")
        .map(|row| row["messages"].clone()).unwrap_or_else(|| json!([]))
}

#[test]
fn only_what_a_connected_terminal_heard_and_answered_while_connected_stays_in_its_conversation() {
    let (mut w, stand) = hand_opened();
    let first = talk(&w, "First talk");
    w.read_message("main", "First-talk", "First talk");
    w.apply("old", "main", json!({"operation":"comment","thread":first,"body":"Old answer"}));
    let mut log = vec![typed("Before"), answered("Before answer"), typed("Asked before")];
    assert_eq!(connect(&w, "one", &first, HAND).0, 200);
    log.push(answered("Answer to words from before"));
    page(&w, &first, "From the page");
    let text = sent(&stand, "From the page");
    assert!(text.contains("Answer here") && !text.contains("ac workspace reply"), "{text}");
    assert!(!text.contains("First talk") && !text.contains("Old answer") && stand.posts(200).len() == 1, "main handled these");
    w.stop();
    log.extend([typed(&text), answered("Page answer"), typed("Asked at the end")]);
    import(&w, &log);
    w.start();
    copied(&w, &first, "Asked at the end");
    assert!(!w.show()["owed_replies"].to_string().contains(&first));
    let session = route(&w, &first)["session"].as_str().unwrap().to_owned();
    leave(&w, "leave-one", &first);
    let waiting = pending_for(&w, &first).to_string();
    assert!(waiting.contains("Asked at the end") && !waiting.contains("From the page"), "{waiting}");
    log.extend([answered("Answered after leaving"), typed("In the gap"), answered("Gap answer")]);
    w.apply("ordinary", "commander", assign(&w, &first, &session));
    sent(&stand, "Old answer");
    log.push(typed("While only assigned"));
    leave(&w, "leave-ordinary", &first);

    let legacy = talk(&w, "Legacy talk");
    w.read_message("main", "Legacy-talk", "Legacy talk");
    assert_eq!(connect(&w, "five", &legacy, HAND).0, 200);
    page(&w, &legacy, "Page P");
    let envelope = sent(&stand, "Page P");
    w.stop();
    log.extend([typed(&envelope), queued("Queued B"), answered("Shared R")]);
    import(&w, &log);
    w.start();
    copied(&w, &legacy, "Shared R");
    let first_bodies = bodies(&w, &first);
    for outside in ["Answered after leaving", "In the gap", "Gap answer", "While only assigned", "Queued B", "Shared R"] {
        assert!(!first_bodies.iter().any(|body| body == outside), "{first_bodies:?}");
    }
    let view = w.show();
    let said_id = |text: &str| found(&view, "comments", "body", text)["id"].as_str().unwrap().to_owned();
    let (page_p, legacy_b, legacy_r) = (said_id("Page P"), said_id("Queued B"), said_id("Shared R"));
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    let old_source: String = db.query_row("SELECT source FROM workspace_comments WHERE id=?1", [&legacy_r], |r| r.get(0)).unwrap();
    let mut old_source: Value = serde_json::from_str(&old_source).unwrap();
    old_source["record"]["answers"] = json!([[&legacy_b, 0]]);
    let old_source = old_source.to_string();
    let old_digest = ac_agents::storage::digest(old_source.as_bytes());
    db.execute("UPDATE workspace_comments SET source=?1,digest=?2 WHERE id=?3", rusqlite::params![&old_source, &old_digest, &legacy_r]).unwrap();
    db.execute("DELETE FROM workspace_message_outcomes WHERE source IN (?1,?2) AND kind='answered'", [&page_p, &legacy_b]).unwrap();
    db.execute("DELETE FROM workspace_requests WHERE key IN (SELECT key FROM workspace_requests WHERE json_extract(request,'$.command.source') IN (?1,?2))", [&page_p, &legacy_b]).unwrap();
    db.execute("INSERT INTO workspace_message_outcomes(id,thread,source,kind,reference,reason) VALUES (?1,?2,?3,'answered',?1,NULL)", rusqlite::params![&legacy_r, &legacy, &legacy_b]).unwrap();
    drop(db);
    let answer = |view: &Value, thread: &str, text: &str| view["recent"]["said"].as_array().unwrap().iter()
        .find(|row| row["thread"] == thread && row["text"] == text).unwrap()["answer"].clone();
    for _ in 0..2 {
        w.stop();
        w.start();
        until("legacy recovery", || {
            let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
            let linked: bool = db.query_row("SELECT EXISTS(SELECT 1 FROM workspace_message_outcomes WHERE source=?1 AND reference=?2)", [&page_p, &legacy_r], |r| r.get(0)).unwrap();
            linked.then_some(())
        });
        let view = w.show_in_view("commander", "first");
        assert_eq!(answer(&view, &legacy, "Page P")["id"], legacy_r);
        assert_eq!(answer(&view, &legacy, "Queued B")["id"], legacy_r);
        let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
        let current: (String, String) = db.query_row("SELECT source,digest FROM workspace_comments WHERE id=?1", [&legacy_r], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
        assert_eq!(current, (old_source.clone(), old_digest.clone()));
        let links: Vec<String> = db.prepare("SELECT id||'/'||reference FROM workspace_message_outcomes WHERE kind='answered' AND source IN (?1,?2) ORDER BY source").unwrap()
            .query_map([&page_p, &legacy_b], |r| r.get(0)).unwrap().collect::<rusqlite::Result<_>>().unwrap();
        assert_eq!(links, [format!("terminal-answer-{legacy_r}-{page_p}/{legacy_r}"), format!("{legacy_r}/{legacy_r}")]);
        let amendment: i64 = db.query_row("SELECT json_extract(receipt,'$.result.amendment') FROM workspace_requests WHERE key=?1", [format!("terminal-answer-{legacy_r}-{page_p}")], |r| r.get(0)).unwrap();
        assert_eq!(amendment, 0);
        assert_eq!(bodies(&w, &legacy).iter().filter(|body| body.as_str() == "Shared R").count(), 1);
    }
    leave(&w, "leave-legacy", &legacy);
    assert_eq!(pending_for(&w, &legacy), json!([]));
    w.stop();
    w.start();
    assert_eq!(pending_for(&w, &legacy), json!([]));

    assert_eq!(connect(&w, "reconnect-legacy", &legacy, HAND).0, 200);
    w.apply("amend-recovered-page", "commander", amend(&legacy, &page_p, "Page P amended after answer"));
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    db.execute("DELETE FROM workspace_message_outcomes WHERE source=?1 AND kind='answered'", [&page_p]).unwrap();
    db.execute("DELETE FROM workspace_requests WHERE key IN (SELECT key FROM workspace_requests WHERE json_extract(request,'$.command.source')=?1)", [&page_p]).unwrap();
    drop(db);
    w.stop();
    w.start();
    log.extend([typed("Recovery probe"), answered("Recovery probe answer")]);
    import(&w, &log);
    copied(&w, &legacy, "Recovery probe answer");
    let view = w.show_in_view("commander", "first");
    assert_eq!(answer(&view, &legacy, "Page P amended after answer"), Value::Null);
    assert_eq!(answer(&view, &legacy, "Queued B")["id"], legacy_r);
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    let links: i64 = db.query_row("SELECT COUNT(*) FROM workspace_message_outcomes WHERE source=?1 AND reference=?2", [&page_p, &legacy_r], |r| r.get(0)).unwrap();
    assert_eq!(links, 0);
    drop(db);
    leave(&w, "leave-reconnected-legacy", &legacy);

    let control = talk(&w, "Control talk");
    page(&w, &control, "Control page");
    w.apply("control-before-before", "commander", amend(&control, "Control-page", "Control page amended"));
    assert_eq!(connect(&w, "six", &control, HAND).0, 200);
    let envelope = sent(&stand, "Control page amended");
    w.stop();
    log.extend([typed(&envelope), queued("Control B"), answered("Control answer")]);
    import(&w, &log);
    w.start();
    copied(&w, &control, "Control answer");
    let view = w.show_in_view("commander", "first");
    let control_r = found(&w.show(), "comments", "body", "Control answer")["id"].as_str().unwrap().to_owned();
    assert_eq!(answer(&view, &control, "Control page amended")["id"], control_r);
    assert_eq!(answer(&view, &control, "Control B")["id"], control_r);
    leave(&w, "leave-control", &control);
    assert_eq!(pending_for(&w, &control), json!([]));
    assert_eq!(connect(&w, "seven", &control, HAND).0, 200);
    w.apply("control-after-answer", "commander", amend(&control, "Control-page", "Control page redelivered"));
    sent(&stand, "Control page redelivered");
    leave(&w, "leave-control-again", &control);
    let waiting = pending_for(&w, &control);
    let rows = waiting.as_array().unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["body"], json!("Control page redelivered"));
    let view = w.show_in_view("commander", "first");
    assert_eq!(answer(&view, &control, "Control page redelivered"), Value::Null);
}

#[test]
fn disconnecting_waits_for_text_being_typed_and_nothing_is_typed_after_it() {
    let (w, stand) = hand_opened();
    let (thread, other) = (talk(&w, "Talk"), talk(&w, "Other"));
    let hand = |state: &str| stand.set(vec![pane("%1", "claude", HAND, state, json!({"delivery":"typed"}))]);
    hand("working");
    assert_eq!(connect(&w, "one", &thread, HAND).0, 200);
    let session = route(&w, &thread)["session"].as_str().unwrap().to_owned();
    w.issue_key(&session);
    let claim = post(&w, &session, "hook-claims", json!({"session":HAND}));
    assert_eq!(claim, (200, json!({"text":null})), "a hook that asks anyway gets nothing");
    stand.rounds();
    assert!(!w.directory.path().join("run/agent-company/pending").join(HAND).exists(), "a hook hands it nothing");
    let elsewhere = assign(&w, &other, "main");
    stand.holds(true);
    hand("idle");
    stand.asked();
    let start = Instant::now();
    w.apply("elsewhere", "commander", elsewhere);
    assert!(start.elapsed() < Duration::from_secs(5), "typing here held up another conversation");
    std::thread::scope(|scope| {
        let leaving = scope.spawn(|| leave(&w, "leave", &thread));
        std::thread::sleep(Duration::from_millis(1500));
        let early = leaving.is_finished();
        stand.holds(false);
        leaving.join().unwrap();
        assert!(!early, "the disconnect answered while text was still being typed");
    });
    page(&w, &thread, "After leaving");
    stand.rounds();
    assert_eq!(stand.posts(200).len(), 1);
}

#[test]
fn a_terminal_with_another_role_cannot_connect_and_a_connected_one_takes_no_other_role() {
    let (w, stand) = hand_opened();
    let (thread, other) = (talk(&w, "Talk"), talk(&w, "Other"));
    let listed = w.read("commander", &format!("connect?thread={thread}"), &[]);
    let why: Vec<&str> = listed["panes"].as_array().unwrap().iter().map(|one| one["obstacle"].as_str().unwrap_or_default()).collect();
    assert!(matches!(why[..], ["", shared, agy, main] if shared.contains("does not say for certain") && agy.contains("cannot type into agy") && main.contains("main's own session")), "{listed}");
    let refused = |key: &str, thread: &str, provider: &str, why: &str| {
        let (status, body) = connect(&w, key, thread, provider);
        assert!(status == 409 && body["error"].as_str().unwrap().contains(why), "{status} {body}");
    };
    refused("changed", &thread, "thread-shown-earlier", "no longer runs");
    w.apply("task", "commander", json!({"operation":"open","title":"Task","body":"Do.","requirements":"Done.","consumer":"commander","session":null}));
    refused("task", "ws-task-task", HAND, "Only a conversation that main holds");
    assert_eq!(connect(&w, "one", &thread, HAND).0, 200);
    refused("twice", &other, HAND, "already receives");
    let session = route(&w, &thread)["session"].as_str().unwrap().to_owned();
    let source = w.show()["comments"][0]["source"].clone();
    w.apply("end-main", "commander", json!({"operation":"revoke_commission","commission":"commission","reason":"Next main"}));
    w.apply("twin", "commander", json!({"operation":"register","session":"twin","engine":"claude","provider_session":HAND,"label":"twin"}));
    let roles = [
        ("grant", json!({"operation":"grant","session":session,"scope":{"kind":"company"},"capabilities":["work"],"source":source,"reason":"Work"})),
        ("enrol", json!({"operation":"commission","role":"main","sessions":["twin"],"scope":{"kind":"company"},"capabilities":["manage","work"],"source":source,"reason":"Next main"})),
        ("assign", assign(&w, &other, &session)),
        ("discuss", json!({"operation":"discuss","target":{"kind":"main"},"body":"New talk","session":session})),
    ];
    for (key, command) in &roles {
        let (status, body) = post(&w, "commander", "commands", json!({"key":key,"command":command}));
        assert!(status == 409 && body["error"].as_str().unwrap().contains("disconnect it first"), "{key}: {status} {body}");
    }
    leave(&w, "leave", &thread);
    let [grant, others @ ..] = roles;
    w.apply(grant.0, "commander", grant.1);
    refused("granted", &thread, HAND, "under a grant");
    for (key, command) in others {
        w.apply(key, "commander", command);
    }
    stand.set(vec![pane("%1", "claude", HAND, "idle", json!({"delivery":"typed","state_approx":true}))]);
    refused("vague", &thread, HAND, "does not say for certain");
}
