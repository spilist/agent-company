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

fn retro_body(view: &serde_json::Value) -> &str {
    let thread = &view["retro"]["latest"]["thread"];
    view["comments"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["thread"] == *thread && c["id"].as_str().unwrap().ends_with("-body"))
        .unwrap()["body"]
        .as_str()
        .unwrap()
}

/// Reports the daily mutation run's test review as its observe request does.
fn review(w: &Workspace, key: &str, valid: u64, summary: &str) {
    w.apply(
        key,
        "worker-a",
        json!({"operation":"observe","valid_seconds":valid,"readings":[
        {"subject":"mutation test review","level":"attention","summary":summary},
        {"subject":"Overlord exchange","level":"unknown","summary":"upstream unavailable"}]}),
    );
}

fn next_retro(w: &mut Workspace) -> String {
    let first = w.show()["retro"]["latest"]["id"].clone();
    w.stop();
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    // Retro IDs have second precision. Advance past the previous ID before restarting.
    until(5, || {
        db.query_row(
            "SELECT strftime('%s','now') > strftime('%s',max(window_end)) FROM workspace_retros",
            [],
            |row| row.get(0),
        )
        .unwrap()
    });
    db.execute(
        "UPDATE workspace_retros SET window_end = datetime(window_end, '-26 hours')",
        [],
    )
    .unwrap();
    drop(db);
    w.start();
    until(90, || w.show()["retro"]["latest"]["id"] != first);
    retro_body(&w.show()).to_owned()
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
    super::conversation::start(&w);
    for key in ["manual", "queued", "smooth"] {
        w.apply(key, "commander", json!({"operation":"open","title":key,"body":"Review a change","requirements":"Check publication","session":"worker-a","consumer":"commander"}));
    }
    for (key, task, note) in [
        ("old", "manual", "rebase conflict"),
        ("again", "manual", "rebase repeated on repair"),
        ("early", "manual", "none checked"),
        ("late", "manual", "cache-wait private-sentinel"),
        ("retry", "manual", "cache-wait same repair"),
        ("next", "queued", "cache-wait repeated delay"),
        ("clear", "smooth", "none timed"),
    ] {
        w.apply(key, "worker-a", json!({"operation":"comment","thread":format!("ws-{task}-task"),"body":format!("ac:friction:{note}")}));
    }
    w.stop();
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    db.execute(
        "UPDATE workspace_settings SET value = CAST(strftime('%s','now','-2 days') AS INTEGER) WHERE key='retro_install_unix'",
        [],
    )
    .unwrap();
    db.execute(
        "UPDATE workspace_comments SET recorded_at='2020-01-01T00:00:00Z' WHERE id IN ('old','early','late')",
        [],
    )
    .unwrap();
    drop(db);
    w.start();
    until(90, || !w.show()["retro"]["latest"].is_null());

    let view = w.show();
    let latest = view["retro"]["latest"].clone();
    let thread = latest["thread"].as_str().unwrap().to_owned();
    let body = retro_body(&view);
    for section in [
        "끝난 일",
        "막힌 일",
        "사령관 결정",
        "열린 약속",
        "레거시에서 옮긴 것",
        "일일 테스트 검토",
    ] {
        assert!(body.contains(section), "{body}");
    }
    assert!(
        body.contains("cache-wait · 누적 2건 · ws-manual-task/late, ws-queued-task/next"),
        "{body}"
    );
    assert!(
        body.contains("마찰 없음 · 누적 1건 · ws-smooth-task/clear"),
        "{body}"
    );
    assert!(!body.contains("rebase"), "{body}");
    assert!(!body.contains("private-sentinel"), "{body}");
    // Empty sections stay empty and the
    // migration count stays unknown without a ledger.
    assert!(body.contains("해당 기록 없음"), "{body}");
    assert!(
        body.contains("이관 원장이 없어 확인할 수 없습니다"),
        "{body}"
    );
    assert!(body.contains("열린 목표"), "{body}");
    // No daily mutation run reported a test review or an exchange, so each says it was not observed.
    assert!(
        body.contains(
            "일일 테스트 검토\n- 관측되지 않았습니다\nOverlord 양방향 점검\n- 관측되지 않았습니다\n"
        ),
        "{body}"
    );
    assert_eq!(view["questions"], json!([]));
    assert_eq!(view["decisions"], json!([]));
    assert_eq!(
        view["comments"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|c| c["thread"] == thread)
            .count(),
        1
    );
    assert!(body.contains(latest["next_proposal"].as_str().unwrap()));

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

    // Main can follow the same cause through an owner and a comparable run.
    let change =
        "cache-wait · owner worker-a · move seed off Verify · baseline 68s · check ws-smooth-task";
    let outcome = "cache-wait · ws-smooth-task/clear · seed started after Verify · 68s to 0s";
    for (key, note) in [("owner", change), ("result", outcome)] {
        w.apply(
            key,
            "worker-a",
            json!({"operation":"comment","thread":thread,"body":note}),
        );
    }
    let view = w.show();
    let replies: Vec<_> = view["comments"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| c["thread"] == thread && c["actor"] == "worker-a")
        .map(|c| c["body"].as_str().unwrap())
        .collect();
    assert_eq!(replies, [change, outcome]);

    // The schedule itself is commander-set and readable.
    w.apply(
        "retro-schedule",
        "commander",
        json!({"operation":"retro","hour":0,"minute":0,"period_hours":24,"reason":"Test the noon board"}),
    );
    let view = w.show();
    assert_eq!(view["retro"]["time_kst"], json!("00:00"));
    assert_eq!(view["retro"]["latest"]["id"], latest["id"]);

    let basis = &view["threads"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == thread)
        .unwrap()["basis"];
    let revised = w.apply("follow-up", "commander", json!({"operation":"question","thread":thread,"basis":basis,"body":"Keep this schedule?","options":[],"respondent":"commander","affects":[],"supersedes":null}));
    assert_eq!(revised["result"]["supersedes"], json!(null));
    w.apply("confirmed","commander",json!({"operation":"answer","thread":thread,"question":"follow-up","basis":revised["result"]["response_basis"],"body":"Keep it"}));
    assert_eq!(w.show()["decisions"], json!([]));

    // Straddle the body within one second, then record a cause during a delayed tick's gap.
    for (key, task, note) in [
        ("same-second", "queued", "rebase new conflict"),
        ("gap", "smooth", "delay measured"),
        ("repair", "manual", "cache-wait repeated"),
    ] {
        w.apply(key, "worker-a", json!({"operation":"comment","thread":format!("ws-{task}-task"),"body":format!("ac:friction:{note}")}));
    }
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    db.execute(
        "UPDATE workspace_comments SET recorded_at = strftime('%Y-%m-%dT%H:%M:%fZ','now','-26 hours')
         WHERE id IN ('next','same-second',?1)",
        [format!("{}-body", latest["id"].as_str().unwrap())],
    ).unwrap();
    db.execute(
        "UPDATE workspace_comments SET recorded_at = strftime('%Y-%m-%dT%H:%M:%fZ','now','-25 hours') WHERE id='gap'",
        [],
    )
    .unwrap();
    drop(db);
    // A reported test review is repeated as read, not as "not observed".
    let reviewed = "Test review: 1 test file changed since the reviewed commit";
    review(&w, "review-read", 86400, reviewed);
    let second = next_retro(&mut w);
    assert!(second.contains("- attention ("), "{second}");
    assert!(
        second.contains("Overlord 양방향 점검\n- unknown (")
            && second.contains("upstream unavailable"),
        "{second}"
    );
    assert!(second.contains(reviewed), "{second}");
    assert!(
        second.contains("rebase · 누적 2건 · ws-manual-task/old, ws-queued-task/same-second"),
        "{second}"
    );
    assert!(second.contains("ws-smooth-task/gap"), "{second}");
    assert!(
        !second.contains("cache-wait") && !second.contains("마찰 없음"),
        "{second}"
    );
    w.apply("again-gap","worker-a",json!({"operation":"comment","thread":"ws-smooth-task","body":"ac:friction:delay on repair"}));
    // A daily reading left unrefreshed past its validity reads expired rather than current.
    let expired = "Test review: reading left to expire";
    review(&w, "review-expired", 86400, expired);
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    db.execute(
        "UPDATE workspace_readings SET observed_at=strftime('%Y-%m-%dT%H:%M:%fZ','now','-2 days') WHERE subject='mutation test review'",
        [],
    )
    .unwrap();
    drop(db);
    let third = next_retro(&mut w);
    assert!(!third.contains("누적"), "{third}");
    assert!(third.contains("만료된 읽기 ("), "{third}");
    assert!(third.contains(expired), "{third}");
}

#[test]
fn two_retros_preserve_a_real_question_without_adding_decisions_or_pushes() {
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
    let view = w.show();
    let thread = &view["retro"]["latest"]["thread"];
    let basis = &view["threads"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == *thread)
        .unwrap()["basis"];
    w.apply("real-choice","commander",json!({"operation":"question","thread":thread,"basis":basis,"body":"Which release?","options":["A","B"],"respondent":"commander","affects":[],"supersedes":null}));
    let path = w.store.join("journal.sqlite3");
    let counts = || {
        let db = rusqlite::Connection::open(&path).unwrap();
        db.query_row(
            "SELECT count(*) FROM workspace_push_outbox WHERE kind='decision'",
            [],
            |row| row.get::<_, i64>(0),
        )
        .unwrap()
    };
    let before = counts();
    assert_eq!(before, 1);
    next_retro(&mut w);
    let view = w.show();
    assert_eq!(view["questions"].as_array().unwrap().len(), 1);
    assert_eq!(view["questions"][0]["id"], "real-choice");
    assert_eq!(view["questions"][0]["current"], true);
    assert_eq!(view["decisions"][0]["question"], "real-choice");
    assert_eq!(counts(), before);
}
