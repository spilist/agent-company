use super::{OWN, begun, pane, say, sql};
use serde_json::json;
use std::{process::Command, time::Duration};

#[test]
fn main_with_owed_reply_is_nudged_only_when_idle_and_after_the_interval() {
    let (w, stand, thread) = begun(
        "codex",
        vec![pane("%1", "codex", OWN, "working", json!({}))],
    );
    let records = [
        json!({"type":"session_meta","payload":{"id":"nudge-source"}}),
        json!({"type":"response_item","timestamp":"2026-12-05T00:00:00Z","payload":{"type":"message","role":"user","id":"nudge-event","content":[{"type":"input_text","text":"Be main"}]}}),
    ];
    let snapshot =
        super::super::import_records(&w, &w.directory.path().join("nudge-source.jsonl"), &records);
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
    assert_eq!(refused["expect_idle"], true);
    assert_eq!(refused["expect_session_id"], OWN);
    assert!(stand.posts(200).is_empty());
    stand.draft("");
    let sent = stand.post(200, 0);
    assert!(
        sent["text"]
            .as_str()
            .unwrap()
            .contains(&format!("ac workspace reply '{thread}'"))
    );
    stand.rounds();
    assert_eq!(stand.posts(200).len(), 1, "same debt is throttled");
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
    let changed = stand.post(200, 1);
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
    let _ = stand.post(200, 2);
    say(&w, "worker-a", &thread, "answered-nudge");
    say(&w, "worker-a", &second, "answered-second");
    std::thread::sleep(Duration::from_secs(5));
    assert_eq!(stand.posts(200).len(), 3, "replies clear the debts");
}
