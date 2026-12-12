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
    let original = &view["questions"][0];
    let basis = &view["threads"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == thread)
        .unwrap()["basis"];
    let revised = w.apply("follow-up", "commander", json!({"operation":"question","thread":thread,"basis":basis,"body":"Keep this schedule?","options":[],"respondent":"commander","affects":[],"supersedes":null}));
    assert_eq!(revised["result"]["supersedes"], original["id"]);
    w.apply("confirmed","commander",json!({"operation":"answer","thread":thread,"question":"follow-up","basis":revised["result"]["response_basis"],"body":"Keep it"}));
    assert_eq!(w.show()["decisions"], json!([]));
}

#[test]
fn two_periods_of_retro_leave_only_the_latest_decision_open_and_push_it() {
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
    drop(db);
    // A decision device makes the controller capture pushes like the
    // push_events fixture does.
    let devices = rusqlite::Connection::open(w.store.join("push-devices.sqlite3")).unwrap();
    devices.execute_batch("CREATE TABLE IF NOT EXISTS devices (id TEXT PRIMARY KEY, route TEXT NOT NULL, endpoint TEXT UNIQUE, decisions INTEGER NOT NULL, comments INTEGER NOT NULL); INSERT INTO devices(id,route,endpoint,decisions,comments) VALUES ('test_device_123456','overlord','https://push.example.test/sub',1,1);").unwrap();
    drop(devices);
    w.start();
    until(90, || !w.show()["retro"]["latest"].is_null());
    let first = w.show()["retro"]["latest"]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let first_q = w.show()["questions"].as_array().unwrap()[0]["id"]
        .as_str()
        .unwrap()
        .to_owned();

    // Two days later: backdate the last window end past the period and restart.
    w.stop();
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    db.execute(
        "UPDATE workspace_retros SET window_end = datetime(window_end, '-26 hours')",
        [],
    )
    .unwrap();
    drop(db);
    w.start();
    until(90, || {
        w.show()["retro"]["latest"]["id"].as_str().unwrap() != first
    });

    let view = w.show();
    let questions = view["questions"].as_array().unwrap().clone();
    assert_eq!(questions.len(), 2, "one decision per period: {view}");
    let (old, next) = (
        questions
            .iter()
            .find(|q| q["id"].as_str().unwrap() == first_q)
            .unwrap(),
        questions
            .iter()
            .find(|q| q["id"].as_str().unwrap() != first_q)
            .unwrap(),
    );
    assert_eq!(
        old["superseded_by"].as_str().unwrap(),
        next["id"].as_str().unwrap(),
        "the prior unanswered retro is replaced, not piled: {view}"
    );
    assert_eq!(
        next["supersedes"].as_str().unwrap(),
        first_q,
        "the new retro names the prior one: {view}"
    );
    assert_eq!(
        next["current"], true,
        "the new retro is the open decision: {view}"
    );
    assert_eq!(
        view["decisions"].as_array().unwrap().len(),
        1,
        "level 0 shows the latest retro only: {view}"
    );
    assert_eq!(
        view["decisions"][0]["question"], next["id"],
        "the visible decision is the new one: {view}"
    );
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    let pushes: Vec<String> = db
        .prepare("SELECT id FROM workspace_push_outbox WHERE kind='decision' ORDER BY sequence")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .map(|r| r.unwrap())
        .collect();
    assert_eq!(
        pushes.len(),
        2,
        "each retro decision reaches the outbox: {pushes:?}"
    );
    assert!(
        pushes
            .last()
            .map(|id| id.contains(next["id"].as_str().unwrap()))
            .unwrap_or(false),
        "the latest outbox row names the new decision: {pushes:?}"
    );
    w.apply("redo", "commander", json!({"operation":"request_mend","thread":next["thread"],"question":next["id"],"reason":"Clarify"}));
    w.apply("withdraw", "commander", json!({"operation":"withdraw_question","thread":next["thread"],"question":next["id"],"reason":"Settled in person"}));
    assert_eq!(w.show()["decisions"], json!([]));
    assert_eq!(
        db.query_row(
            "SELECT count(*) FROM workspace_push_outbox WHERE kind='decision'",
            [],
            |row| row.get::<_, i64>(0)
        )
        .unwrap(),
        2
    );
    w.stop();
    db.execute(
        "UPDATE workspace_retros SET window_end = datetime(window_end, '-52 hours')",
        [],
    )
    .unwrap();
    drop(db);
    w.start();
    until(90, || w.show()["questions"].as_array().unwrap().len() == 3);
    let view = w.show();
    assert_eq!(view["questions"][1]["state"], "withdrawn");
    assert_eq!(view["questions"][2]["supersedes"], serde_json::Value::Null);
    assert_eq!(view["decisions"].as_array().unwrap().len(), 1);
}
