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

pub(crate) fn peer_debts(w: &Workspace) -> Vec<Value> {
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
fn a_held_relay_gets_one_correction_in_a_named_order_and_the_old_reply_cannot_clear_it() {
    let w = Workspace::new();
    let thread = start(&w);
    let (server, token) = relay(&w, &thread, "worker-b");
    let post = |args| call(&server.url, &token, "record_statement", args);
    let evidence = || {
        serde_json::from_str::<Value>(&call(&server.url, &token, "evidence", json!({})).1).unwrap()
    };
    let list = rpc("tools/list", json!({}));
    let (_, list) = send("POST", &server.url, Some(&token), &list);
    let list: Value = serde_json::from_str(&list).unwrap();
    let mut tools = list["result"]["tools"].as_array().unwrap().iter();
    let schema = &tools.find(|t| t["name"] == "record_statement").unwrap()["inputSchema"];
    assert_eq!(schema["properties"]["previous_revision"]["type"], "string");
    let required = schema["required"].as_array().unwrap();
    assert!(!required.contains(&json!("previous_revision")));
    let (_, status) = call(&server.url, &token, "status", json!({}));
    assert!(status.contains("previous_revision"), "{status}");
    assert!(post(say("11", Some("10"), "Not yet")).0);
    assert!(peer_debts(&w).is_empty());
    let original = say("10", None, "Before");
    let first = post(original.clone());
    assert!(!first.0);
    assert_eq!(post(original.clone()), first);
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
        assert!(failed && message.contains("Unconfirmed"), "{rev} {prev:?}");
    }
    let (other, other_token) = relay(&w, &thread, "worker-a");
    let other = |name, args| call(&other.url, &other_token, name, args);
    assert!(other("record_statement", say("next", Some("10"), "Different")).0);
    assert_eq!(other("evidence", json!({})), (false, "[]".into()));
    let prior = peer_debts(&w);
    assert_eq!(prior.len(), 1);
    let prior = &prior[0];
    assert!(prior["body"].as_str().unwrap().ends_with("Before"));

    let id = &prior["comment"];
    let mark = |digest: &Value| json!({"operation":"acknowledge","thread":thread,"comment":id,"digest":digest});
    let answer = |digest: &Value, body: &str| json!({"operation":"comment","thread":thread,"body":body,"in_reply_to":id,"reply_digest":digest});
    w.apply("read", "worker-a", mark(&prior["digest"]));
    w.apply("before", "worker-a", answer(&prior["digest"], "Earlier"));
    assert!(peer_debts(&w).is_empty());
    let edit = say("a", Some("10"), "After");
    let receipt = post(edit.clone());
    assert!(!receipt.0);
    assert_eq!(post(original), first);
    assert_eq!(post(edit.clone()), receipt);
    assert!(post(say("a", Some("10"), "Replace it again")).0);
    assert!(post(say("branch", Some("10"), "Late stale input")).0);
    let debts = peer_debts(&w);
    assert_eq!(debts.len(), 1);
    assert_eq!(debts[0]["comment"], *id);
    let now = &debts[0]["digest"];
    assert_ne!(*now, prior["digest"]);
    let corrected = &w.show()["comments"][1];
    assert_eq!(corrected["relay"]["text"], "After");
    assert_eq!(corrected["amended"]["digest"], *now);
    assert_eq!(corrected["acknowledged_by"], json!([]));
    assert_eq!(corrected["actor"], "worker-b");
    assert_eq!(corrected["source"]["event"], *id);
    let kept = corrected["amended"]["original"].as_str().unwrap();
    assert!(kept.ends_with("Before"), "{kept}");
    assert_eq!(evidence()[0]["outcomes"], json!([]));
    assert_eq!(evidence()[0]["amended"], corrected["amended"]);
    let stale = answer(&prior["digest"], "Stale answer");
    w.reject("outdated", "worker-a", stale);
    let unlabelled =
        json!({"operation":"amend","thread":thread,"comment":id,"body":"Unlabelled overwrite"});
    w.reject("unlinked", "worker-b", unlabelled);
    w.apply("read-new", "worker-a", mark(now));
    assert_eq!(peer_debts(&w).len(), 1);
    w.apply("after", "worker-a", answer(now, "Current response"));
    assert!(peer_debts(&w).is_empty());
    let outcomes = evidence()[0]["outcomes"].clone();
    assert_eq!(outcomes.as_array().unwrap().len(), 1);
    assert_eq!(outcomes[0]["reply"]["body"], "Current response");
    assert!(!post(say("b", Some("a"), "Third")).0);
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    let sql = "SELECT group_concat(substr(body,-5),' ') FROM (SELECT body FROM workspace_amendments WHERE comment=?1 ORDER BY sequence)";
    let edits: String = db
        .query_row(sql, [id.as_str().unwrap()], |r| r.get(0))
        .unwrap();
    assert_eq!(edits, "After Third");
    assert_eq!(post(edit), receipt);
    assert_eq!(peer_debts(&w).len(), 1);
    let binding = crate::conversation::binding(1, "worker-b");
    w.apply("handoff", "worker-b", binding);
    assert!(post(say("c", Some("b"), "Now main")).0);
    assert_eq!(evidence()[0]["relay"]["text"], "Third");
}

#[test]
fn competing_edits_of_the_same_relay_only_advance_one_predecessor_once() {
    let w = Workspace::new();
    let thread = start(&w);
    let (server, token) = relay(&w, &thread, "worker-b");
    let race = |previous: Option<&str>, revisions: [&'static str; 2]| {
        let post = |rev| {
            call(
                &server.url,
                &token,
                "record_statement",
                say(rev, previous, rev),
            )
        };
        let failed = std::thread::scope(|scope| {
            let first = scope.spawn(|| post(revisions[0]).0);
            let second = post(revisions[1]).0;
            [first.join().unwrap(), second]
        });
        assert_ne!(failed[0], failed[1]);
        revisions[usize::from(failed[0])]
    };
    let mut winner = race(None, ["origin", "other"]);
    for edits in [["a", "b"], ["c", "d"], ["e", "f"], ["g", "h"], ["i", "j"]] {
        winner = race(Some(winner), edits);
    }
    assert_eq!(w.show()["comments"][1]["relay"]["text"], winner);
    assert_eq!(peer_debts(&w).len(), 1);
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
