use super::{OWN, Workspace, begun, pane, receiver, say, seen, sql, until};
use serde_json::json;
use std::{
    process::Command,
    time::{Duration, Instant},
};

fn bind_main(w: &Workspace) {
    let records = [
        json!({"type":"session_meta","payload":{"id":"nudge-source"}}),
        json!({"type":"response_item","timestamp":"2026-12-05T00:00:00Z","payload":{"type":"message","role":"user","id":"nudge-event","content":[{"type":"input_text","text":"Be main"}]}}),
    ];
    let snapshot =
        super::super::import_records(w, &w.directory.path().join("nudge-source.jsonl"), &records);
    let source = json!({"session":"nudge-source","event":"nudge-event","snapshot":snapshot});
    w.apply("nudge-commission", "commander", json!({"operation":"commission","role":"main","sessions":["worker-a"],"scope":{"kind":"company"},"capabilities":["manage"],"source":source,"reason":"Fixture main"}));
    assert!(
        Command::new(env!("CARGO_BIN_EXE_ac"))
            .args(["workspace", "key"])
            .arg(&w.store)
            .arg("worker-a")
            .output()
            .unwrap()
            .status
            .success()
    );
    w.apply("nudge-bind", "worker-a", json!({"operation":"bind","commission":"nudge-commission","generation":0,"session":"worker-a","reason":"Fixture main","evidence":[{"reference":"fixture","observation":"Session enrolled"}]}));
}

#[test]
fn main_with_owed_reply_is_nudged_only_when_idle_and_after_the_interval() {
    let (w, stand, thread) = begun(
        "codex",
        vec![pane("%1", "codex", OWN, "working", json!({}))],
    );
    bind_main(&w);
    // The message has already been delivered; a reply is still owed.
    sql(
        &w,
        "INSERT INTO workspace_acknowledgements(session,comment,recorded_at,amendment) SELECT 'worker-a',id,recorded_at,0 FROM workspace_comments WHERE id='request'",
    );
    stand.rounds();
    assert!(stand.posts(200).is_empty());
    stand.set(vec![pane("%1", "codex", OWN, "idle", json!({}))]);
    stand.draft("human is typing");
    let refused = stand.post(409, 0);
    let since = Instant::now();
    assert_eq!(refused["expect_idle"], true);
    assert_eq!(refused["expect_session_id"], OWN);
    stand.draft("");
    stand.rounds();
    assert!(stand.posts(200).is_empty(), "a refusal waits like a reminder");
    say(&w, "commander", &thread, "after-refusal");
    let message = stand.post(200, 0);
    assert!(message["text"].as_str().unwrap().contains("> after-refusal"));
    assert!(since.elapsed() < Duration::from_secs(30), "a refusal holds no message");
    sql(&w, "UPDATE workspace_deliveries SET seen_at=sent_at");
    sql(
        &w,
        "UPDATE workspace_nudges SET sent_at=strftime('%Y-%m-%dT%H:%M:%fZ','now','-181 seconds')",
    );
    let sent = stand.post(200, 1);
    assert!(
        sent["text"]
            .as_str()
            .unwrap()
            .contains(&format!("ac workspace reply '{thread}'"))
    );
    stand.rounds();
    assert_eq!(stand.posts(200).len(), 2, "same debt is throttled");
    sql(
        &w,
        "UPDATE workspace_nudges SET sent_at=strftime('%Y-%m-%dT%H:%M:%fZ','now','-31 seconds')",
    );
    stand.set(vec![pane("%1", "codex", OWN, "working", json!({}))]);
    w.apply("second-request", "commander", json!({"operation":"open","title":"Second","body":"A second debt","requirements":"Reply","session":"worker-a","consumer":"commander"}));
    let second = w.show()["threads"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] != thread)
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_owned();
    sql(
        &w,
        "INSERT INTO workspace_acknowledgements(session,comment,recorded_at,amendment) SELECT 'worker-a',id,recorded_at,0 FROM workspace_comments WHERE id='second-request'",
    );
    stand.set(vec![pane("%1", "codex", OWN, "idle", json!({}))]);
    let changed = stand.post(200, 2);
    let text = changed["text"].as_str().unwrap();
    assert!(text.contains(&second));
    assert!(
        !text.contains(&thread),
        "a new debt does not bypass another debt's cooldown"
    );
    sql(
        &w,
        "UPDATE workspace_nudges SET sent_at=strftime('%Y-%m-%dT%H:%M:%fZ','now','-181 seconds')",
    );
    let _ = stand.post(200, 3);
    say(&w, "worker-a", &thread, "answered-nudge");
    say(&w, "worker-a", &second, "answered-second");
    std::thread::sleep(Duration::from_secs(5));
    assert_eq!(stand.posts(200).len(), 4, "replies clear the debts");
}

#[test]
fn commander_input_wakes_main_after_a_guard_refusal_without_a_reminder_taking_its_place() {
    let main = |state, extra| vec![pane("%1", "claude", OWN, state, extra)];
    let (w, stand, thread) = begun("claude", main("working", json!({})));
    bind_main(&w);
    receiver(&w, "busy");
    let start = Instant::now();
    say(&w, "commander", &thread, "page-comment");
    let asked = w.apply("choice", "worker-a", json!({
        "operation":"question","thread":thread,"basis":w.show()["threads"][0]["basis"],
        "body":"Which route?","respondent":"commander","options":[],"affects":[],"supersedes":null
    }))["result"].clone();
    w.apply(
        "decision",
        "commander",
        json!({
            "operation":"answer","thread":thread,"question":"choice",
            "basis":asked["response_basis"],"body":"Page answer"
        }),
    );
    stand.rounds();
    assert!(stand.posts(200).is_empty());
    stand.screen("history\n\x1b[39m❯\u{a0}\x1b[38;5;2mPRIVATE-DRAFT");
    stand.answers(Some((409, "agent input is not clear")));
    stand.set(main("idle", json!({})));
    for i in 0..2 {
        let refused = stand.post(409, i);
        assert!(refused["text"].as_str().unwrap().contains("> Page answer"));
    }
    let waiting = receiver(&w, "ready");
    assert!(
        waiting["detail"]
            .as_str()
            .unwrap()
            .contains("agent input is not clear")
    );
    let ids = waiting["refused"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| m["id"].as_str().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(ids, ["request", "page-comment", "decision"]);
    let log = std::fs::read_to_string(w.directory.path().join("server.stderr")).unwrap();
    assert_eq!(log.matches("ac delivery refused").count(), 1, "{log}");
    assert!(
        log.contains("page-comment")
            && log.contains("decision")
            && log.contains("subsequent_prompt=cursor(2,1) marker=chevron-nbsp trailing=plain")
    );
    assert!(!log.contains("Page answer") && !log.contains("PRIVATE-DRAFT"));
    stand.answers(None);
    let sent = stand.post(200, 0);
    let text = sent["text"].as_str().unwrap();
    assert!(text.contains("> Page answer") && text.contains("> page-comment"));
    assert_eq!(sent["expect_idle"], true);
    assert_eq!(sent["expect_session_id"], OWN);
    stand.set(main("working", json!({"latest_request":text})));
    until("main observed the commander's input", || {
        seen(&w, 0).then_some(())
    });
    eprintln!(
        "page comment and decision observed in {:?}",
        start.elapsed()
    );
    assert!(start.elapsed() < Duration::from_secs(60));
    assert!(receiver(&w, "ready").get("refused").is_none());
    assert_eq!(stand.posts(200).len(), 1);
}
