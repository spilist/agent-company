use super::Workspace;
use serde_json::json;
use std::time::{Duration, Instant};

fn until(seconds: u64, mut done: impl FnMut() -> bool) {
    let started = Instant::now();
    while !done() {
        assert!(
            started.elapsed() < Duration::from_secs(seconds),
            "timed out waiting for the retro"
        );
        std::thread::sleep(Duration::from_millis(200));
    }
}

#[test]
fn the_controller_writes_a_grounded_retro_at_the_top_once_per_period() {
    let mut w = Workspace::new();
    let view = w.show();
    assert_eq!(view["retro"]["time_kst"], json!("09:00"));
    assert_eq!(view["retro"]["period_hours"], json!(24));

    // Only the commander may move the schedule; out-of-range values are refused too.
    w.reject(
        "retro-not-commander",
        "worker-a",
        json!({"operation":"retro","hour":8,"minute":0,"period_hours":24,"reason":"Earlier"}),
    );
    w.reject(
        "retro-range",
        "commander",
        json!({"operation":"retro","hour":24,"minute":0,"period_hours":24,"reason":"Too late"}),
    );
    w.reject(
        "retro-period-range",
        "commander",
        json!({"operation":"retro","hour":9,"minute":0,"period_hours":0,"reason":"Too short"}),
    );

    // The first retro waits for the scheduled KST time after install, so the
    // fixture is installed two days ago and restarted at the due time. Move
    // the schedule to 00:00 KST first so "today's scheduled time" is in the
    // past at any wall clock and the test does not depend on the hour.
    w.apply(
        "retro-early",
        "commander",
        json!({"operation":"retro","hour":0,"minute":0,"period_hours":24,"reason":"Make the first retro due at any wall clock"}),
    );
    w.stop();
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    db.execute(
        "UPDATE workspace_settings SET value = CAST(strftime('%s','now','-2 days') AS INTEGER) WHERE key='retro_install_unix'",
        [],
    )
    .unwrap();
    drop(db);
    w.start();
    until(90, || !w.show()["retro"]["latest"].is_null());

    let view = w.show();
    let latest = view["retro"]["latest"].clone();
    let thread = latest["thread"].as_str().unwrap().to_owned();
    let body = view["comments"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["thread"] == thread.as_str() && c["id"].as_str().unwrap().ends_with("-body"))
        .unwrap()["body"]
        .as_str()
        .unwrap()
        .to_owned();
    for section in [
        "끝난 일",
        "막힌 일",
        "사령관 결정",
        "열린 약속",
        "레거시에서 옮긴 것",
    ] {
        assert!(body.contains(section), "{body}");
    }
    // Nothing was recorded in the window, so nothing is invented, and the
    // legacy approximation is disclosed instead of presented as a ledger.
    assert!(body.contains("창 안 없음"), "{body}");
    assert!(body.contains("원장이 없어"), "{body}");
    let goals = view["comments"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["thread"] == thread.as_str() && c["id"].as_str().unwrap().ends_with("-goals"))
        .unwrap()["body"]
        .as_str()
        .unwrap()
        .to_owned();
    assert!(goals.contains("목표·실험 정하기"), "{goals}");
    assert!(goals.contains("WIP"), "{goals}");
    assert!(goals.contains("제안"), "{goals}");
    assert_eq!(
        latest["next_proposal"],
        goals.lines().nth(1).unwrap().to_owned()
    );
    // The periodic ask is a level-0 decision, not prose.
    let questions = view["questions"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|q| q["thread"] == thread.as_str())
        .collect::<Vec<_>>();
    assert_eq!(questions.len(), 1, "retro asks one decision: {view}");
    assert_eq!(questions[0]["respondent"], json!("commander"));

    // Only one retro posts for the period, drawn first on its board.
    std::thread::sleep(Duration::from_secs(6));
    let view = w.show();
    assert_eq!(view["retro"]["latest"]["id"], latest["id"]);
    let other = view["boards"]["list"]
        .as_array()
        .unwrap()
        .iter()
        .find(|b| b["key"] == "other")
        .unwrap();
    assert_eq!(other["threads"][0], thread.as_str());

    // The schedule itself is commander-set and readable.
    w.apply(
        "retro-schedule",
        "commander",
        json!({"operation":"retro","hour":0,"minute":0,"period_hours":24,"reason":"Test the noon board"}),
    );
    let view = w.show();
    assert_eq!(view["retro"]["time_kst"], json!("00:00"));
    assert_eq!(view["retro"]["latest"]["id"], latest["id"]);
}

#[test]
fn a_push_capture_failure_keeps_the_retro_post_and_counts_it() {
    let mut w = Workspace::new();
    w.apply(
        "retro-early",
        "commander",
        json!({"operation":"retro","hour":0,"minute":0,"period_hours":24,"reason":"Make the first retro due at any wall clock"}),
    );
    w.stop();
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    db.execute(
        "UPDATE workspace_settings SET value = CAST(strftime('%s','now','-2 days') AS INTEGER) WHERE key='retro_install_unix'",
        [],
    )
    .unwrap();
    // Outbox capture then fails inside the retro tick; the post must survive
    // and the failure must count like the command path counts it. A trigger
    // aborts every insert deterministically; server startup only recreates
    // the table when missing (IF NOT EXISTS), so this survives the restart.
    db.execute(
        "CREATE TRIGGER retro_capture_fail BEFORE INSERT ON workspace_push_outbox BEGIN SELECT RAISE(ABORT, 'test'); END",
        [],
    )
    .unwrap();
    drop(db);
    w.start();
    until(90, || !w.show()["retro"]["latest"].is_null());
    let view = w.show();
    let thread = view["retro"]["latest"]["thread"].as_str().unwrap();
    let questions = view["questions"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|q| q["thread"] == thread)
        .collect::<Vec<_>>();
    assert_eq!(
        questions.len(),
        1,
        "the decision survives the capture failure: {view}"
    );
    assert_eq!(
        view["push"]["capture_failed"],
        json!(1),
        "the failure counts: {view}"
    );
}
