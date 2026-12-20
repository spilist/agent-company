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

#[test]
fn finding_a_sessions_debts_seeks_the_commanders_comments_instead_of_reading_every_comment() {
    let w = Workspace::new();
    start(&w);
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    db.execute_batch(include_str!("../delivery/main_history.sql"))
        .unwrap();
    let query = messages::MESSAGES;
    for (session, peers) in [(Some("worker-a"), true), (Some("worker-b"), false)] {
        let plan: Vec<String> = db
            .prepare(&format!("EXPLAIN QUERY PLAN {query}"))
            .unwrap()
            .query_map(rusqlite::params![session, peers], |r| r.get(3))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        let reads_all_comments = |line: &&String| {
            line.as_str() == "SCAN c"
                || line.starts_with("SCAN workspace_comments")
                || line.contains("AUTOMATIC")
        };
        let scans: Vec<_> = plan.iter().filter(reads_all_comments).collect();
        assert!(scans.is_empty(), "{scans:?} in {plan:?}");
        assert!(
            plan.iter()
                .any(|line| line.contains("workspace_commander_comments")),
            "{plan:?}"
        );
    }
}

#[test]
fn the_bind_part_of_the_history_leaves_the_events_other_readers_loaded() {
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
    let events = |db: &rusqlite::Connection| -> i64 {
        db.query_row(
            "SELECT count(*) FROM main_events WHERE operation='acknowledge'",
            [],
            |r| r.get(0),
        )
        .unwrap()
    };
    assert_eq!(events(&db), 1);
    let (_, binds) = history.split_once("-- binds\n").unwrap();
    assert!(
        binds
            .lines()
            .filter(|line| !line.starts_with("--"))
            .all(|line| !line.contains("main_events"))
    );
    db.execute_batch(binds).unwrap();
    assert_eq!(events(&db), 1, "the acknowledgements are still there");
    let fill = binds
        .split(';')
        .find(|s| s.trim_start().starts_with("INSERT INTO main_binds"))
        .unwrap();
    let plan: Vec<String> = db
        .prepare(&format!("EXPLAIN QUERY PLAN {fill}"))
        .unwrap()
        .query_map([], |r| r.get(3))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap();
    assert!(
        plan.iter()
            .any(|l| l.contains("USING INDEX workspace_request_operation"))
            && !plan
                .iter()
                .any(|l| l.starts_with("SCAN workspace_requests")),
        "{plan:?}"
    );
}

#[test]
fn main_asks_to_claim_input_only_while_the_commander_has_input_for_it() {
    let w = Workspace::new();
    start(&w);
    w.apply("handoff", "worker-b", binding(1, "worker-b"));
    let marker = w
        .directory
        .path()
        .join("run/agent-company/input/fixture-worker-b");
    for _ in 0..100 {
        if marker.exists() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    assert!(
        marker.exists(),
        "the commander's first message waits for main"
    );
    let handed = said(hook(
        &w,
        "PostToolBatch",
        json!({"session_id":"fixture-worker-b"}),
    ));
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
    assert!(!marker.exists(), "nothing waits once main has read it");
    assert_eq!(
        said(hook(
            &w,
            "PostToolBatch",
            json!({"session_id":"fixture-worker-b"})
        )),
        ""
    );
    w.apply(
        "again",
        "commander",
        json!({"operation":"comment","thread":owed[0]["thread"],"body":"One more."}),
    );
    assert!(
        marker.exists(),
        "a new message is waiting by the time the receipt returns"
    );
}

#[test]
fn main_still_claims_input_unless_this_controller_published_that_none_waits() {
    let w = Workspace::new();
    start(&w);
    w.apply("handoff", "worker-b", binding(1, "worker-b"));
    let run = w.directory.path().join("run/agent-company");
    let (marker, published) = (
        run.join("input/fixture-worker-b"),
        run.join("input-published"),
    );
    for _ in 0..100 {
        if marker.exists() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    assert!(marker.exists() && published.is_dir());
    fs::remove_file(&marker).unwrap();
    fs::remove_dir_all(&published).unwrap();
    let handed = said(hook(
        &w,
        "PostToolBatch",
        json!({"session_id":"fixture-worker-b"}),
    ));
    assert!(
        handed.contains("Own this product's first-use journey"),
        "pending commander input must not be skipped: {handed}"
    );
}

#[test]
fn main_skips_the_claim_when_this_controller_published_that_nothing_waits_for_it() {
    let w = Workspace::new();
    start(&w);
    w.apply("handoff", "worker-b", binding(1, "worker-b"));
    let run = w.directory.path().join("run/agent-company");
    let (marker, published) = (
        run.join("input/fixture-worker-b"),
        run.join("input-published"),
    );
    for _ in 0..100 {
        if marker.exists() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    assert!(published.is_dir());
    fs::remove_file(&marker).unwrap();
    assert_eq!(
        said(hook(
            &w,
            "PostToolBatch",
            json!({"session_id":"fixture-worker-b"})
        )),
        "",
        "published, and no input waits"
    );
}

#[test]
fn main_still_claims_a_commander_message_committed_after_a_refresh_read_no_input() {
    let w = Workspace::new();
    start(&w);
    w.apply("handoff", "worker-b", binding(1, "worker-b"));
    let run = w.directory.path().join("run/agent-company");
    let (marker, published) = (
        run.join("input/fixture-worker-b"),
        run.join("input-published"),
    );
    for _ in 0..100 {
        if marker.exists() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    let handed = said(hook(
        &w,
        "PostToolBatch",
        json!({"session_id":"fixture-worker-b"}),
    ));
    assert!(handed.contains("Own this product's first-use journey"));
    let owed = shown(&w, "worker-b");
    w.apply(
        "read",
        "worker-b",
        json!({"operation":"acknowledge","thread":owed[0]["thread"],"comment":owed[0]["comment"],"digest":owed[0]["digest"]}),
    );
    let stale = fs::read_dir(&published)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .find(|path| path.extension().is_none())
        .unwrap();
    let before = fs::read_to_string(&stale).unwrap();
    assert_eq!(
        said(hook(
            &w,
            "PostToolBatch",
            json!({"session_id":"fixture-worker-b"})
        )),
        "",
        "nothing waits and the publication is current"
    );
    rusqlite::Connection::open(w.store.join("journal.sqlite3"))
        .unwrap()
        .execute_batch("UPDATE workspace_deliveries SET seen_at=sent_at WHERE seen_at IS NULL")
        .unwrap();
    w.apply(
        "again",
        "commander",
        json!({"operation":"comment","thread":owed[0]["thread"],"body":"One more."}),
    );
    fs::remove_file(&marker).unwrap();
    fs::write(&stale, &before).unwrap();
    let claimed = said(hook(
        &w,
        "PostToolBatch",
        json!({"session_id":"fixture-worker-b"}),
    ));
    assert!(
        claimed.contains("One more."),
        "a publication computed before the commit must not hide it: {claimed}"
    );
}
