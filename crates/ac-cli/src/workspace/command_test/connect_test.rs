use super::*;
use crate::{conversation::found, fixture::{amend, claude_answered, import_claude_named, claude_queued, claude_typed}};

const HAND: &str = "thread-by-hand";

fn call(w: &Workspace, actor: &str, path: &str, body: Option<Value>) -> (u16, Value) {
    let (url, key) = (format!("{}/api/{path}", w.endpoint), w.authorization(actor));
    let mut response = match body {
        Some(body) => w.http.post(url).header("Authorization", key).send_json(body),
        None => w.http.get(url).header("Authorization", key).call(),
    }.unwrap();
    (response.status().as_u16(), response.body_mut().read_json().unwrap())
}

fn connect(w: &Workspace, key: &str, thread: &str, provider: &str) -> (u16, Value) {
    call(w, "commander", "connect", Some(json!({"key":key,"thread":thread,"pane":"%1","provider_session":provider})))
}

fn route(w: &Workspace, id: &str) -> Value {
    found(&w.show(), "threads", "id", id).clone()
}

fn leave(w: &Workspace, key: &str, id: &str) {
    let at = route(w, id);
    w.apply(key, "commander", json!({"operation":"return_thread","thread":id,"generation":at["generation"],"session":at["session"]}));
}

fn now() -> String {
    std::thread::sleep(Duration::from_millis(5));
    let db = rusqlite::Connection::open_in_memory().unwrap();
    let at = db.query_row("SELECT strftime('%Y-%m-%dT%H:%M:%fZ','now')", [], |row| row.get(0)).unwrap();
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

fn left_for_main(w: &Workspace, thread: &str) -> String {
    found(&w.show()["delivery"], "pending", "thread", thread)["messages"].to_string()
}

fn pending_for(w: &Workspace, thread: &str) -> Value {
    w.show()["delivery"]["pending"].as_array().unwrap().iter()
        .find(|row| row["thread"] == thread && row["session"] == "main")
        .map(|row| row["messages"].clone()).unwrap_or_else(|| json!([]))
}

#[test]
fn only_what_a_connected_terminal_heard_and_answered_while_connected_stays_in_its_conversation() {
    let (mut w, stand) = hand_opened();
    let (first, second) = (talk(&w, "First talk"), talk(&w, "Second talk"));
    let view = w.show();
    for (id, thread) in [("First-talk", &first), ("Second-talk", &second)] {
        let read = found(&view, "comments", "id", id);
        w.apply(&format!("heard-{id}"), "main", json!({"operation":"acknowledge","thread":thread,"comment":id,"digest":read["source"]["snapshot"]}));
    }
    w.apply("old", "main", json!({"operation":"comment","thread":first,"body":"Old answer"}));
    let mut log = vec![typed("Before"), answered("Before answer"), typed("Asked before")];
    assert_eq!(connect(&w, "one", &first, HAND).0, 200);
    let owed = |w: &Workspace| w.show()["owed_replies"].to_string().contains(&first);
    assert!(!owed(&w), "main already answered what came before");
    log.push(answered("Answer to words from before"));
    page(&w, &first, "From the page");
    let text = sent(&stand, "From the page");
    assert!(text.contains("Answer here") && !text.contains("ac workspace reply"), "{text}");
    assert!(!text.contains("First talk") && !text.contains("Old answer") && stand.posts(200).len() == 1, "main handled these");
    w.stop();
    log.extend([typed(&text), answered("Page answer")]);
    let (inside_row, mut q, mut ans) = (typed("Inside"), queued("Inside too"), answered("Inside answer"));
    std::mem::swap(&mut q["timestamp"], &mut ans["timestamp"]);
    log.extend([inside_row, q, ans, typed("Asked at the end")]);
    import(&w, &log);
    w.start();
    copied(&w, &first, "Asked at the end");
    assert!(!owed(&w), "answered in the terminal");
    let session = route(&w, &first)["session"].as_str().unwrap().to_owned();
    leave(&w, "leave-one", &first);
    let waiting = left_for_main(&w, &first);
    assert!(waiting.contains("Asked at the end") && !waiting.contains("From the page"), "{waiting}");
    assert!(!w.show()["main_brief"]["instructions"].to_string().contains("Inside") && !owed(&w));

    log.extend([answered("Answered after leaving"), typed("In the gap"), answered("Gap answer")]);
    w.apply("ordinary", "commander", assign(&w, &first, &session));
    sent(&stand, "Old answer");
    log.push(typed("While only assigned"));
    leave(&w, "leave-ordinary", &first);
    page(&w, &second, "Unread");
    w.apply("before", "commander", amend(&second, "Second-talk", "Changed after main read it"));
    assert_eq!(connect(&w, "two", &second, HAND).0, 200);
    let both = sent(&stand, "Changed after main read it");
    assert!(both.contains("Unread"), "{both}");
    log.extend([typed(&both), answered("Second answer")]);
    import(&w, &log);
    copied(&w, &second, "Second answer");
    let view = w.show();
    let said_comment = |text: &str| found(&view, "comments", "body", text)["id"].as_str().unwrap().to_owned();
    let (a_id, b_id, r_id) = (said_comment("Changed after main read it"), said_comment("Unread"), said_comment("Second answer"));
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    let answers: i64 = db.query_row("SELECT json_array_length(json_extract(source,'$.record.answers')) FROM workspace_comments WHERE id=?1", [&r_id], |r| r.get(0)).unwrap();
    assert_eq!(answers, 2);
    db.execute("DELETE FROM workspace_message_outcomes WHERE source IN (?1,?2) AND kind='answered'", [&a_id, &b_id]).unwrap();
    db.execute("DELETE FROM workspace_requests WHERE key IN (SELECT key FROM workspace_requests WHERE json_extract(request,'$.command.source') IN (?1,?2))", [&a_id, &b_id]).unwrap();
    db.execute("INSERT INTO workspace_message_outcomes(id,thread,source,kind,reference,reason) VALUES (?1,?2,?3,'answered',?1,NULL)", rusqlite::params![&r_id, &second, &b_id]).unwrap();
    drop(db);
    for _ in 0..2 {
        w.stop();
        w.start();
        until("legacy backfill", || {
            let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
            let linked: bool = db.query_row("SELECT EXISTS(SELECT 1 FROM workspace_message_outcomes WHERE source=?1 AND reference=?2)", [&a_id, &r_id], |r| r.get(0)).unwrap();
            linked.then_some(())
        });
        let view = w.show_in_view("commander", "first");
        let answer = |text: &str| view["recent"]["said"].as_array().unwrap().iter()
            .find(|row| row["thread"] == second && row["text"] == text).unwrap()["answer"]["id"].clone();
        assert_eq!((answer("Changed after main read it"), answer("Unread")), (json!(r_id), json!(r_id)));
        let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
        let rows: Vec<String> = db.prepare("SELECT source||'/'||id||'/'||reference FROM workspace_message_outcomes WHERE kind='answered' AND source IN (?1,?2) ORDER BY source").unwrap()
            .query_map([&a_id, &b_id], |r| r.get(0)).unwrap().collect::<rusqlite::Result<_>>().unwrap();
        assert_eq!(rows, [format!("{a_id}/terminal-answer-{r_id}-{a_id}/{r_id}"), format!("{b_id}/{r_id}/{r_id}")]);
        assert_eq!(bodies(&w, &second).iter().filter(|b| b.as_str() == "Second answer").count(), 1);
    }
    w.apply("amended-a", "commander", amend(&second, "Second-talk", "Amended after delivery"));
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    db.execute("DELETE FROM workspace_message_outcomes WHERE source=?1 AND kind='answered'", [&a_id]).unwrap();
    db.execute("DELETE FROM workspace_requests WHERE key IN (SELECT key FROM workspace_requests WHERE json_extract(request,'$.command.source')=?1)", [&a_id]).unwrap();
    drop(db);
    w.stop();
    w.start();
    log.extend([typed("Probe"), answered("Probe answer")]);
    import(&w, &log);
    copied(&w, &second, "Probe answer");
    let view = w.show_in_view("commander", "first");
    let answer = |text: &str| view["recent"]["said"].as_array().unwrap().iter()
        .find(|row| row["thread"] == second && row["text"] == text).unwrap()["answer"]["id"].as_str().map(str::to_owned);
    assert_eq!((answer("Amended after delivery"), answer("Unread")), (None, Some(r_id.clone())));
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    let a_links: i64 = db.query_row("SELECT COUNT(*) FROM workspace_message_outcomes WHERE source=?1 AND reference=?2", [&a_id, &r_id], |r| r.get(0)).unwrap();
    assert_eq!(a_links, 0);
    w.apply("inside", "commander", amend(&second, "Unread", "Changed after its answer"));
    log.extend([typed(&sent(&stand, "Changed after its answer")), answered("Third answer")]);
    import(&w, &log);
    copied(&w, &second, "Third answer");
    w.apply("last", "commander", amend(&second, "Unread", "Changed and not answered"));
    sent(&stand, "Changed and not answered");
    leave(&w, "leave-two", &second);
    let waiting = left_for_main(&w, &second);
    assert!(waiting.contains("Amended after delivery") && waiting.contains("Changed and not answered") && !waiting.contains("Second answer"), "{waiting}");
    assert_eq!(bodies(&w, &second), ["Amended after delivery", "Changed and not answered", "Second answer", "Probe", "Probe answer", "Third answer"]);
    assert_eq!(bodies(&w, &first), ["First talk", "Old answer", "From the page", "Page answer", "Inside", "Inside too", "Inside answer", "Asked at the end"]);
    let view = w.show_in_view("commander", "first");
    let answer_of = |text: &str| {
        view["recent"]["said"].as_array().unwrap().iter()
            .find(|row| row["thread"] == first && row["text"] == text).unwrap()["answer"].clone()
    };
    let (inside, inside_too) = (answer_of("Inside"), answer_of("Inside too"));
    assert_eq!(inside["text"], json!("Inside answer"));
    assert_eq!(inside["id"], inside_too["id"]);
    import(&w, &log);
    copied(&w, &first, "Asked at the end");
    assert_eq!(bodies(&w, &first).iter().filter(|b| b.as_str() == "Inside answer").count(), 1);
    let view = w.show();
    let said_comment = |text: &str| found(&view, "comments", "body", text)["id"].as_str().unwrap().to_owned();
    let (inside_id, too_id, reply_id) = (said_comment("Inside"), said_comment("Inside too"), inside["id"].as_str().unwrap().to_owned());
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    let outcomes: Vec<String> = db.prepare("SELECT reference FROM workspace_message_outcomes WHERE source IN (?1,?2) AND kind='answered'").unwrap()
        .query_map([&inside_id, &too_id], |r| r.get(0)).unwrap().collect::<rusqlite::Result<_>>().unwrap();
    assert_eq!(outcomes, [reply_id.as_str(), reply_id.as_str()]);
    db.execute("DELETE FROM workspace_message_outcomes WHERE source=?1", [&too_id]).unwrap();
    db.execute("DELETE FROM workspace_requests WHERE key IN (SELECT key FROM workspace_requests WHERE json_extract(request,'$.command.source')=?1)", [&too_id]).unwrap();
    drop(db);
    w.stop();
    w.start();
    until("backfill", || {
        let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
        let linked: bool = db.query_row("SELECT EXISTS(SELECT 1 FROM workspace_message_outcomes WHERE source=?1 AND reference=?2)", [&too_id, &reply_id], |r| r.get(0)).unwrap();
        linked.then_some(())
    });
    assert_eq!(bodies(&w, &first).iter().filter(|b| b.as_str() == "Inside answer").count(), 1);

    let more = [
        ("Direct-talk", talk(&w, "Direct talk")),
        ("Boundary-talk", talk(&w, "Boundary talk")),
        ("Legacy-talk", talk(&w, "Legacy talk")),
        ("Control-talk", talk(&w, "Control talk")),
    ];
    let view = w.show();
    for (id, thread) in &more {
        let read = found(&view, "comments", "id", id);
        w.apply(&format!("heard-{id}"), "main", json!({"operation":"acknowledge","thread":thread,"comment":id,"digest":read["source"]["snapshot"]}));
    }
    let (direct, boundary, legacy, control) = (more[0].1.clone(), more[1].1.clone(), more[2].1.clone(), more[3].1.clone());

    assert_eq!(connect(&w, "three", &direct, HAND).0, 200);
    log.extend([typed("Direct A"), queued("Direct B")]);
    import(&w, &log);
    copied(&w, &direct, "Direct A");
    copied(&w, &direct, "Direct B");
    let view = w.show();
    let direct_a = found(&view, "comments", "body", "Direct A")["id"].as_str().unwrap().to_owned();
    let direct_b = found(&view, "comments", "body", "Direct B")["id"].as_str().unwrap().to_owned();
    w.apply("amend-direct-a", "commander", amend(&direct, &direct_a, "Direct A amended"));
    log.push(answered("Direct answer"));
    import(&w, &log);
    copied(&w, &direct, "Direct answer");
    w.stop();
    w.start();
    let view = w.show_in_view("commander", "first");
    let direct_answer = |text: &str| view["recent"]["said"].as_array().unwrap().iter()
        .find(|row| row["thread"] == direct && row["text"] == text).unwrap()["answer"]["id"].as_str().map(str::to_owned);
    let direct_r = found(&w.show(), "comments", "body", "Direct answer")["id"].as_str().unwrap().to_owned();
    assert_eq!((direct_answer("Direct A amended"), direct_answer("Direct B")), (None, Some(direct_r.clone())));
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    let direct_links: Vec<String> = db.prepare("SELECT source||'/'||reference FROM workspace_message_outcomes WHERE kind='answered' AND source IN (?1,?2)").unwrap()
        .query_map([&direct_a, &direct_b], |r| r.get(0)).unwrap().collect::<rusqlite::Result<_>>().unwrap();
    assert_eq!(direct_links, [format!("{direct_b}/{direct_r}")]);
    drop(db);
    leave(&w, "leave-direct", &direct);

    log.extend([typed("Closed question"), answered("Closed answer")]);
    import(&w, &log);
    let before_connect = now();
    assert_eq!(connect(&w, "four", &boundary, HAND).0, 200);
    let mut pre_connect = answered("Pre-connect S");
    pre_connect["timestamp"] = json!(before_connect);
    log.extend([queued("Queued C"), pre_connect]);
    import(&w, &log);
    copied(&w, &boundary, "Queued C");
    w.stop();
    w.start();
    copied(&w, &boundary, "Queued C");
    let view = w.show_in_view("commander", "first");
    let boundary_answer = view["recent"]["said"].as_array().unwrap().iter()
        .find(|row| row["thread"] == boundary && row["text"] == "Queued C").unwrap()["answer"].clone();
    assert_eq!(boundary_answer, Value::Null);
    assert!(!bodies(&w, &boundary).iter().any(|body| body == "Pre-connect S"));
    leave(&w, "leave-boundary", &boundary);

    assert_eq!(connect(&w, "five", &legacy, HAND).0, 200);
    page(&w, &legacy, "Page P");
    let legacy_envelope = sent(&stand, "Page P");
    w.stop();
    log.extend([typed(&legacy_envelope), queued("Queued B"), answered("Shared R")]);
    import(&w, &log);
    w.start();
    copied(&w, &legacy, "Shared R");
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
    for _ in 0..2 {
        w.stop();
        w.start();
        until("legacy recovery", || {
            let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
            let linked: bool = db.query_row("SELECT EXISTS(SELECT 1 FROM workspace_message_outcomes WHERE source=?1 AND reference=?2)", [&page_p, &legacy_r], |r| r.get(0)).unwrap();
            linked.then_some(())
        });
        let view = w.show_in_view("commander", "first");
        let legacy_answer = |text: &str| view["recent"]["said"].as_array().unwrap().iter()
            .find(|row| row["thread"] == legacy && row["text"] == text).unwrap()["answer"]["id"].clone();
        assert_eq!((legacy_answer("Page P"), legacy_answer("Queued B")), (json!(legacy_r), json!(legacy_r)));
        let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
        let current: (String, String) = db.query_row("SELECT source,digest FROM workspace_comments WHERE id=?1", [&legacy_r], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
        assert_eq!(current, (old_source.clone(), old_digest.clone()));
        let links: Vec<String> = db.prepare("SELECT id||'/'||reference FROM workspace_message_outcomes WHERE kind='answered' AND source IN (?1,?2) ORDER BY source").unwrap()
            .query_map([&page_p, &legacy_b], |r| r.get(0)).unwrap().collect::<rusqlite::Result<_>>().unwrap();
        assert_eq!(links, [format!("terminal-answer-{legacy_r}-{page_p}/{legacy_r}"), format!("{legacy_r}/{legacy_r}")]);
        let amendment: i64 = db.query_row("SELECT json_extract(receipt,'$.result.amendment') FROM workspace_requests WHERE key=?1", [format!("terminal-answer-{legacy_r}-{page_p}")], |r| r.get(0)).unwrap();
        assert_eq!(amendment, 0);
        assert_eq!(bodies(&w, &legacy).iter().filter(|body| body.as_str() == "Shared R").count(), 1);
        drop(db);
    }
    leave(&w, "leave-legacy", &legacy);
    assert_eq!(pending_for(&w, &legacy), json!([]));
    w.stop();
    w.start();
    assert_eq!(pending_for(&w, &legacy), json!([]));

    page(&w, &control, "Control page");
    w.apply("control-before-before", "commander", amend(&control, "Control-page", "Control page amended"));
    assert_eq!(connect(&w, "six", &control, HAND).0, 200);
    let control_envelope = sent(&stand, "Control page amended");
    w.stop();
    log.extend([typed(&control_envelope), queued("Control B"), answered("Control answer")]);
    import(&w, &log);
    w.start();
    copied(&w, &control, "Control answer");
    let view = w.show_in_view("commander", "first");
    let control_r = found(&w.show(), "comments", "body", "Control answer")["id"].as_str().unwrap().to_owned();
    let control_answer = |text: &str| view["recent"]["said"].as_array().unwrap().iter()
        .find(|row| row["thread"] == control && row["text"] == text).unwrap()["answer"]["id"].clone();
    assert_eq!((control_answer("Control page amended"), control_answer("Control B")), (json!(control_r), json!(control_r)));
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
    let control_answer = view["recent"]["said"].as_array().unwrap().iter()
        .find(|row| row["thread"] == control && row["text"] == "Control page redelivered").unwrap()["answer"].clone();
    assert_eq!(control_answer, Value::Null);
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
    let claim = call(&w, &session, "hook-claims", Some(json!({"session":HAND})));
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
    let (_, listed) = call(&w, "commander", &format!("connect?thread={thread}"), None);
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
        let (status, body) = call(&w, "commander", "commands", Some(json!({"key":key,"command":command})));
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
