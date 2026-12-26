use super::{Workspace, hook, said};
use crate::{
    conversation::{binding, start},
    delivery::delivery_relief::key,
    success,
};
#[path = "../owed_messages.rs"]
mod messages;
use serde_json::{Value, json};
use std::{fs, process::Command};

fn asked(w: &Workspace, actor: &str) -> Vec<Value> {
    let secret = std::fs::read_to_string(w.credential(actor)).unwrap();
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .build()
        .into();
    let mut answer = agent
        .post(format!("{}/api/hook-replies", w.endpoint))
        .header("authorization", format!("Bearer {}", secret.trim()))
        .send_json(json!({"session":format!("fixture-{actor}"),"peer_replies":true}))
        .unwrap();
    let body: Value = answer.body_mut().read_json().unwrap();
    body["owed"].as_array().unwrap().clone()
}

fn shown(w: &Workspace, session: &str) -> Vec<Value> {
    w.show()["owed_replies"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|row| row["session"] == session)
        .cloned()
        .collect()
}

fn identity(rows: &[Value]) -> Vec<(String, String, String, String)> {
    let text = |row: &Value, key: &str| row[key].as_str().unwrap().to_owned();
    let mut found: Vec<_> = rows
        .iter()
        .map(|row| {
            (
                text(row, "thread"),
                text(row, "comment"),
                text(row, "digest"),
                text(row, "actor"),
            )
        })
        .collect();
    found.sort();
    found
}

fn agree(w: &Workspace, main: &str, others: &[&str], step: &str) -> usize {
    let (asked_of_main, shown_to_main) = (asked(w, main), shown(w, main));
    assert_eq!(
        identity(&asked_of_main),
        identity(&shown_to_main),
        "{step}: the hook and the board disagree for {main}"
    );
    for other in others {
        assert!(asked(w, other).is_empty(), "{step}: {other} is not main");
    }
    asked_of_main.len()
}

#[test]
fn the_hook_sees_every_debt_the_board_shows_main_the_moment_it_exists() {
    let w = Workspace::new();
    let thread = start(&w);
    w.apply("register-c","commander",json!({"operation":"register","session":"worker-c","engine":"codex","provider_session":"fixture-worker-c","label":"worker-c"}));
    key(&w, "worker-c");
    let others = ["worker-b", "worker-c"];
    let intent = agree(&w, "worker-a", &others, "the commander's first message");
    assert_eq!(intent, 1);

    let send = |id: &str, body: &str| {
        success(
            Command::new(env!("CARGO_BIN_EXE_ac"))
                .args(["workspace", "reply", "--request", &thread, body])
                .env("AC_WORKSPACE_ENDPOINT", &w.endpoint)
                .env("AC_SESSION_CREDENTIAL", w.credential("worker-c"))
                .env("AC_REPLY_KEY", id)
                .output()
                .unwrap(),
        );
    };
    send("peer-one", "Check the rollout.");
    assert_eq!(agree(&w, "worker-a", &others, "a peer request"), 2);

    let before = asked(&w, "worker-a");
    w.apply(
        "more",
        "commander",
        json!({"operation":"comment","thread":thread,"body":"Please also look at this."}),
    );
    let after = asked(&w, "worker-a");
    assert_ne!(
        identity(&before),
        identity(&after),
        "a message posted just before the hook is seen by it"
    );
    agree(&w, "worker-a", &others, "a newer commander message");

    w.apply(
        "answer",
        "worker-a",
        json!({"operation":"comment","thread":thread,"body":"Answering the commander."}),
    );
    agree(&w, "worker-a", &others, "main's own reply");

    w.apply("handoff", "worker-b", binding(1, "worker-b"));
    agree(
        &w,
        "worker-b",
        &["worker-a", "worker-c"],
        "after the handoff",
    );
    assert!(asked(&w, "worker-a").is_empty());

    for (i, row) in asked(&w, "worker-b").iter().enumerate() {
        w.apply(
            &format!("settle-{i}"),
            "worker-b",
            json!({"operation":"resolve_reply","thread":row["thread"],"source":row["comment"],"digest":row["digest"],"reason":"Settled in the test."}),
        );
    }
    assert_eq!(
        agree(&w, "worker-b", &["worker-a"], "everything settled"),
        0
    );
    assert!(
        asked(&w, "worker-b").is_empty(),
        "asked again, now from memory"
    );
    w.apply(
        "late",
        "commander",
        json!({"operation":"comment","thread":thread,"body":"One more thing."}),
    );
    assert_eq!(agree(&w, "worker-b", &["worker-a"], "after the quiet"), 1);
    let stopped: Value = serde_json::from_str(&said(hook(
        &w,
        "Stop",
        json!({"session_id":"fixture-worker-b"}),
    )))
    .unwrap();
    assert_eq!(
        stopped["decision"], "block",
        "the Stop hook still blocks on the debt"
    );
}

fn plan(db: &rusqlite::Connection, query: &str, params: impl rusqlite::Params) -> Vec<String> {
    let mut plan = db.prepare(&format!("EXPLAIN QUERY PLAN {query}")).unwrap();
    let lines = plan.query_map(params, |r| r.get(3)).unwrap();
    lines.collect::<rusqlite::Result<_>>().unwrap()
}

#[test]
fn finding_debts_seeks_its_rows_and_leaves_the_history_other_readers_loaded() {
    let w = Workspace::new();
    let thread = start(&w);
    let owed = shown(&w, "worker-a");
    w.apply(
        "read",
        "worker-a",
        json!({"operation":"acknowledge","thread":thread,"comment":owed[0]["comment"],"digest":owed[0]["digest"]}),
    );
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    let history = include_str!("../delivery/main_history.sql");
    db.execute_batch(history).unwrap();
    for (session, peers) in [(Some("worker-a"), true), (Some("worker-b"), false)] {
        let plan = plan(
            &db,
            messages::MESSAGES,
            rusqlite::params![session, peers, true, false],
        );
        let reads_all_comments = |line: &String| {
            line == "SCAN c"
                || line.starts_with("SCAN workspace_comments")
                || line.contains("AUTOMATIC")
        };
        assert!(!plan.iter().any(reads_all_comments), "{plan:?}");
        assert!(
            plan.iter()
                .any(|line| line.contains("workspace_commander_comments")),
            "{plan:?}"
        );
    }
    let (_, binds) = history.split_once("-- binds\n").unwrap();
    db.execute_batch(binds).unwrap();
    let events = "SELECT count(*) FROM main_events WHERE operation='acknowledge'";
    let kept: i64 = db.query_row(events, [], |r| r.get(0)).unwrap();
    assert_eq!(kept, 1, "the acknowledgements are still there");
    let fills = history.split(';').filter_map(|part| {
        let start = part.find("INSERT INTO main_")?;
        Some(plan(&db, &part[start..], []))
    });
    let fills: Vec<_> = fills.collect();
    assert_eq!(fills.len(), 2);
    for plan in fills {
        let indexed = |line: &String| line.contains("USING INDEX workspace_request_operation");
        let scans = |line: &String| line.starts_with("SCAN workspace_requests");
        assert!(
            plan.iter().any(indexed) && !plan.iter().any(scans),
            "{plan:?}"
        );
    }
}

#[test]
fn main_claims_a_commander_message_committed_while_markers_were_refreshed() {
    let w = Workspace::new();
    start(&w);
    w.apply("handoff", "worker-b", binding(1, "worker-b"));
    let claim = || {
        said(hook(
            &w,
            "PostToolBatch",
            json!({"session_id":"fixture-worker-b"}),
        ))
    };
    let handed = claim();
    assert!(
        handed.contains("Own this product's first-use journey"),
        "{handed}"
    );
    let owed = shown(&w, "worker-b");
    w.apply(
        "read",
        "worker-b",
        json!({"operation":"acknowledge","thread":owed[0]["thread"],"comment":owed[0]["comment"],"digest":owed[0]["digest"]}),
    );
    assert_eq!(claim(), "", "nothing waits once main has read it");
    rusqlite::Connection::open(w.store.join("journal.sqlite3"))
        .unwrap()
        .execute_batch("UPDATE workspace_deliveries SET seen_at=sent_at WHERE seen_at IS NULL")
        .unwrap();
    w.apply(
        "again",
        "commander",
        json!({"operation":"comment","thread":owed[0]["thread"],"body":"One more."}),
    );
    let run = w.directory.path().join("run/agent-company");
    for stale in ["input", "input-published"] {
        fs::create_dir_all(run.join(stale)).unwrap();
    }
    let claimed = claim();
    assert!(
        claimed.contains("One more."),
        "main's hook claims on every call: {claimed}"
    );
}
