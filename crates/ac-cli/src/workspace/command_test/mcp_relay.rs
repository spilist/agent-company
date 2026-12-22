use super::*;
#[path = "mcp_officer.rs"]
mod officer;

const CHAT: &str = "example/only";

fn relay(w: &Workspace, thread: &str, actor: &str) -> (Entry, String) {
    let path = w.directory.path().join(format!("relay-{actor}"));
    let mut command = entry(w, "127.0.0.1:0", &path, actor, thread, "write");
    command.env("AC_MCP_CONVERSATION", CHAT);
    let server = launch(command);
    (server, fs::read_to_string(path).unwrap())
}

fn say(revision: &str, previous: Option<&str>, text: &str) -> Value {
    let mut statement =
        json!({"conversation":CHAT,"event":"item","role":"user","revision":revision,"text":text});
    if let Some(earlier) = previous {
        statement["previous_revision"] = json!(earlier);
    }
    statement
}

fn peer_debts(w: &Workspace) -> Vec<Value> {
    let key = fs::read_to_string(w.credential("worker-a")).unwrap();
    let mut response = w
        .http
        .post(format!("{}/api/hook-replies", w.endpoint))
        .header("authorization", format!("Bearer {}", key.trim()))
        .send_json(json!({"session":"fixture-worker-a","peer_replies":true}))
        .unwrap();
    assert_eq!(response.status(), 200);
    let hook: Value = response.body_mut().read_json().unwrap();
    hook["owed"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| r["actor"] == "worker-b")
        .cloned()
        .collect()
}

#[test]
fn a_revision_is_opaque_and_an_unknown_order_never_creates_a_second_debt() {
    let w = Workspace::new();
    let thread = start(&w);
    let (server, token) = relay(&w, &thread, "worker-b");
    let post = |args| call(&server.url, &token, "record_statement", args);
    let (_, list) = send(
        "POST",
        &server.url,
        Some(&token),
        &rpc("tools/list", json!({})),
    );
    let tools: Value = serde_json::from_str(&list).unwrap();
    let schema = &tools["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .find(|tool| tool["name"] == "record_statement")
        .unwrap()["inputSchema"];
    assert_eq!(schema["properties"]["previous_revision"]["type"], "string");
    assert!(
        !schema["required"]
            .as_array()
            .unwrap()
            .contains(&json!("previous_revision"))
    );
    assert!(
        call(&server.url, &token, "status", json!({}))
            .1
            .contains("previous_revision")
    );
    let original = say("10", None, "Before");
    let receipt = post(original.clone());
    assert!(!receipt.0);
    assert_eq!(post(original), receipt);
    for (rev, prev) in [
        ("2", None),
        ("11", None),
        ("x", None),
        ("10", None),
        ("x", Some("unknown")),
        ("x", Some("")),
        ("x", Some("x")),
    ] {
        let (failed, message) = post(say(rev, prev, "Different"));
        assert!(
            failed && message.contains("Unconfirmed"),
            "unexpected acceptance of {rev}"
        );
    }
    let (other, other_token) = relay(&w, &thread, "worker-a");
    assert!(
        call(
            &other.url,
            &other_token,
            "record_statement",
            say("next", Some("10"), "Different")
        )
        .0
    );
    assert_eq!(
        call(&other.url, &other_token, "evidence", json!({})),
        (false, "[]".into())
    );
    let debts = peer_debts(&w);
    assert_eq!(debts.len(), 1);
    assert!(debts[0]["body"].as_str().unwrap().ends_with("Before"));
    assert!(w.show()["comments"][1].get("amended").is_none());
}

#[test]
fn a_held_relay_gets_one_correction_and_the_old_reply_cannot_clear_it() {
    let w = Workspace::new();
    let thread = start(&w);
    let (server, token) = relay(&w, &thread, "worker-b");
    let post = |args| call(&server.url, &token, "record_statement", args);
    let original = say("last-label", None, "Before");
    let first = post(original.clone());
    assert!(!first.0);
    let prior = peer_debts(&w).remove(0);
    let id = &prior["comment"];
    let mark = |digest: &Value| json!({"operation":"acknowledge","thread":thread,"comment":id,"digest":digest});
    let answer = |digest: &Value, body: &str| json!({"operation":"comment","thread":thread,"body":body,"in_reply_to":id,"reply_digest":digest});
    w.apply("read", "worker-a", mark(&prior["digest"]));
    w.apply(
        "before",
        "worker-a",
        answer(&prior["digest"], "Earlier response"),
    );
    assert!(peer_debts(&w).is_empty());
    let edit = say("a", Some("last-label"), "After");
    let receipt = post(edit.clone());
    assert!(!receipt.0);
    assert_eq!(post(original), first);
    assert_eq!(post(edit.clone()), receipt);
    assert!(post(say("a", Some("last-label"), "Replace it again")).0);
    assert!(post(say("branch", Some("last-label"), "Late stale input")).0);
    let debts = peer_debts(&w);
    assert_eq!(debts.len(), 1);
    assert_eq!(debts[0]["comment"], *id);
    let now = &debts[0]["digest"];
    assert_ne!(*now, prior["digest"]);
    let view = w.show();
    let corrected = &view["comments"][1];
    assert_eq!(corrected["relay"]["text"], "After");
    assert_eq!(corrected["amended"]["digest"], *now);
    assert_eq!(corrected["acknowledged_by"], json!([]));
    assert_eq!(corrected["actor"], "worker-b");
    assert_eq!(corrected["source"]["event"], *id);
    assert!(
        corrected["amended"]["original"]
            .as_str()
            .unwrap()
            .ends_with("Before")
    );
    let evidence = || {
        serde_json::from_str::<Value>(&call(&server.url, &token, "evidence", json!({})).1).unwrap()
    };
    assert_eq!(evidence()[0]["outcomes"], json!([]));
    assert!(evidence()[0]["amended"].is_object());
    w.reject(
        "outdated",
        "worker-a",
        answer(&prior["digest"], "Stale answer"),
    );
    w.reject(
        "unlinked",
        "worker-b",
        json!({"operation":"amend","thread":thread,"comment":id,"body":"Unlabelled overwrite"}),
    );
    w.apply("read-new", "worker-a", mark(now));
    assert_eq!(peer_debts(&w).len(), 1);
    w.apply("after", "worker-a", answer(now, "Current response"));
    assert!(peer_debts(&w).is_empty());
    assert_eq!(
        evidence()[0]["outcomes"][0]["reply"]["body"],
        "Current response"
    );
    assert_eq!(evidence()[0]["outcomes"].as_array().unwrap().len(), 1);
    assert!(!post(say("b", Some("a"), "Third")).0);
    assert_eq!(post(edit), receipt);
    assert_eq!(evidence()[0]["relay"]["text"], "Third");
    assert_eq!(peer_debts(&w).len(), 1);
    let db = Connection::open(w.store.join("journal.sqlite3")).unwrap();
    let edits: Vec<String> = db
        .prepare("SELECT body FROM workspace_amendments WHERE comment=?1 ORDER BY sequence")
        .unwrap()
        .query_map([id.as_str().unwrap()], |r| r.get(0))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap();
    assert_eq!(edits.len(), 2);
    assert!(edits[0].ends_with("After") && edits[1].ends_with("Third"));
    w.apply(
        "handoff",
        "worker-b",
        crate::conversation::binding(1, "worker-b"),
    );
    assert!(post(say("c", Some("b"), "Now main")).0);
    assert_eq!(evidence()[0]["relay"]["text"], "Third");
}

#[test]
fn competing_edits_of_the_same_relay_only_advance_one_predecessor_once() {
    let w = Workspace::new();
    let thread = start(&w);
    let (server, token) = relay(&w, &thread, "worker-b");
    let post = |args| call(&server.url, &token, "record_statement", args);
    let (early, late) = std::thread::scope(|scope| {
        let early = scope.spawn(|| post(say("origin", None, "Before")));
        let late = post(say("other", None, "Concurrent"));
        (early.join().unwrap(), late)
    });
    assert_ne!(early.0, late.0);
    let original = if early.0 { "other" } else { "origin" };
    let race = |rev| post(say(rev, Some(original), rev));
    let (a, b) = std::thread::scope(|scope| {
        let a = scope.spawn(|| race("left"));
        let b = race("right");
        (a.join().unwrap(), b)
    });
    assert_ne!(a.0, b.0);
    let winner = if a.0 { "right" } else { "left" };
    assert_eq!(w.show()["comments"][1]["relay"]["text"], winner);
    assert_eq!(peer_debts(&w).len(), 1);
    assert!(post(say("late", Some(original), "Stale")).0);
    let fresh = say("follow", Some(winner), "Current");
    assert!(!post(fresh).0);
    assert_eq!(peer_debts(&w).len(), 1);
    assert_eq!(w.show()["comments"][1]["relay"]["text"], "Current");
}

#[test]
fn the_main_reminder_names_only_the_latest_digest_even_after_a_held_edit() {
    use crate::delivery::{Overlord, pane, until};
    let mut w = Workspace::new();
    w.stop();
    let stand = Overlord::start(&w, vec![]);
    w.start();
    let thread = start(&w);
    let ack = |id: &Value, digest: &Value| json!({"operation":"acknowledge","thread":thread,"comment":id,"digest":digest});
    let input = w.show()["comments"][0].clone();
    w.apply(
        "caught-up",
        "worker-a",
        ack(&input["id"], &input["source"]["snapshot"]),
    );
    w.apply(
        "answered",
        "worker-a",
        json!({"operation":"comment","thread":thread,"body":"Ready"}),
    );
    let (server, token) = relay(&w, &thread, "worker-b");
    let post = |args| call(&server.url, &token, "record_statement", args);
    assert!(post(say("edit", Some("original"), "Not yet")).0);
    assert!(peer_debts(&w).is_empty());
    assert!(!post(say("original", None, "First")).0);
    let before = peer_debts(&w).remove(0);
    assert!(!post(say("edit", Some("original"), "Second")).0);
    let edit = peer_debts(&w).remove(0);
    stand.set(vec![pane(
        "%1",
        "codex",
        "fixture-worker-a",
        "idle",
        json!({}),
    )]);
    let reminder = |n: usize, current: &Value, prior: &Value| {
        let text = until("main reminder", || stand.posts(200).into_iter().nth(n))["text"]
            .as_str()
            .unwrap()
            .to_owned();
        assert_eq!(text.matches("Peer request from worker-b").count(), 1);
        assert!(text.contains(before["comment"].as_str().unwrap()));
        assert!(text.contains(current["digest"].as_str().unwrap()));
        assert!(!text.contains(prior["digest"].as_str().unwrap()));
    };
    reminder(0, &edit, &before);
    w.apply(
        "read-edit",
        "worker-a",
        ack(&edit["comment"], &edit["digest"]),
    );
    let latest = say("final", Some("edit"), "Third");
    let receipt = post(latest.clone());
    assert!(!receipt.0);
    assert_eq!(receipt, post(latest));
    reminder(1, &peer_debts(&w).remove(0), &edit);
    stand.rounds();
    assert_eq!(stand.posts(200).len(), 2);
}

#[test]
fn a_legacy_quote_and_goal_proposal_reach_main_as_owed_replies() {
    let w = Workspace::new();
    let thread = start(&w);
    let quote = json!({"name":"record_statement","arguments":{"conversation":"grok/only","event":"u1","revision":"1","text":"Update the map by 16:00"}});
    let goal = json!({"name":"propose_goal","arguments":{"key":"g1","title":"Concept map","intent":"Align three apps"}});
    let sent = run(&w, &thread, "worker-b", &[quote.clone(), goal.clone()]);
    sent.iter()
        .for_each(|r| assert_eq!(r["isError"], false, "{r}"));
    w.apply(
        "chatter",
        "worker-b",
        json!({"operation":"comment","thread":thread,"body":"Unrelated progress"}),
    );
    let debts = peer_debts(&w);
    assert_eq!(debts.len(), 2, "{debts:?}");
    let bodies: Vec<_> = debts
        .iter()
        .map(|d| d["body"].as_str().unwrap().to_owned())
        .collect();
    assert!(
        bodies[0].starts_with("Unverified user quote relayed by a session"),
        "{bodies:?}"
    );
    assert!(bodies[1].starts_with("Session goal proposal"), "{bodies:?}");
    assert!(
        w.show()["owed_replies"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|r| r["actor"] == "worker-b")
            .count()
            == 2
    );
    assert_eq!(run(&w, &thread, "worker-b", &[quote, goal]).len(), 2);
    assert_eq!(peer_debts(&w).len(), 2, "A retry never adds a second debt");
    let first = &debts[0];
    let mark = |d: &Value| json!({"operation":"acknowledge","thread":thread,"comment":d["comment"],"digest":d["digest"]});
    w.apply("read", "worker-a", mark(first));
    w.apply("answer","worker-a",json!({"operation":"comment","thread":thread,"body":"Done","in_reply_to":first["comment"],"reply_digest":first["digest"]}));
    let left = peer_debts(&w);
    assert_eq!(left.len(), 1);
    assert!(
        left[0]["body"]
            .as_str()
            .unwrap()
            .starts_with("Session goal proposal")
    );
    run(
        &w,
        &thread,
        "worker-a",
        &[json!({"name":"propose_goal","arguments":{"key":"own","title":"Own","intent":"Own"}})],
    );
    let owed = w.show()["owed_replies"].clone();
    assert!(
        owed.as_array()
            .unwrap()
            .iter()
            .all(|r| r["actor"] != "worker-a"),
        "main owes itself nothing: {owed}"
    );
}
