use super::super::{super::Workspace, sql, until};
use serde_json::{Value, json};
use std::time::Duration;

fn view(w: &Workspace, view: &str, tag: &str) -> (u16, String, Value) {
    let key = std::fs::read_to_string(w.credential("commander")).unwrap();
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .build()
        .into();
    let mut response = crate::fixture::current(|| {
        agent
            .get(format!("{}/api/state", w.endpoint))
            .header("authorization", format!("Bearer {}", key.trim()))
            .header("ac-view", view)
            .header("if-none-match", tag)
            .call()
            .unwrap()
    });
    let tag = response.headers()["etag"].to_str().unwrap().to_owned();
    let status = response.status().as_u16();
    let body = if status == 200 {
        response.body_mut().read_json().unwrap()
    } else {
        Value::Null
    };
    (status, tag, body)
}

#[test]
fn an_open_board_sees_waits_grow_and_leave_the_week_without_a_write() {
    let mut w = Workspace::new();
    std::fs::write(w.directory.path().join("stats-refresh"), "2").unwrap();
    w.stop();
    w.start();
    w.open();
    let task = "ws-request-task";
    let take = |key: &str| {
        w.apply(
            key,
            "worker-a",
            json!({"operation":"take","task":task,"expected":w.basis()}),
        )
    };
    let wait = |key: &str, sortie: &str| {
        w.apply(key, "worker-a", json!({"operation":"wait","task":task,"expected":w.basis(),"sortie":sortie,"reason":"Waiting for an answer.","resume_when":"The answer arrives.","uncertain":false}));
    };
    let first = take("pickup");
    wait("first-wait", first["result"]["key"].as_str().unwrap());
    w.apply("ready", "commander", json!({"operation":"revise","task":task,"expected":w.basis(),"title":"Recover browser intent","requirements":"A consumer can read the exact original after restart.","consumer":"commander","reason":"Resume after the answer."}));
    let second = take("pickup-again");
    wait("second-wait", second["result"]["key"].as_str().unwrap());
    // The first wait ended a few seconds inside the seven-day window; the second is still open.
    let moved = |key: &str, when: &str| {
        format!(
            "UPDATE journal SET receipt=json_set(receipt,'$.recorded_at',strftime('%Y-%m-%dT%H:%M:%fZ','now',{when})) WHERE key='ws-{key}';"
        )
    };
    sql(
        &w,
        &[
            moved("request", "'-8 days'"),
            moved("pickup", "'-8 days'"),
            moved("first-wait", "'-7 days','-1 hours'"),
            moved("ready", "'-7 days','-30 minutes'"),
            moved("pickup-again", "'-7 days','+8 seconds'"),
        ]
        .concat(),
    );
    // Hold the revision fixed: from here only the clock moves.
    let journal = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    journal.busy_timeout(Duration::from_secs(5)).unwrap();
    journal.execute_batch("BEGIN IMMEDIATE").unwrap();
    let board = view(&w, "board", "none").1;
    let millis = |at: std::time::SystemTime| {
        at.duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_millis() as u64
    };
    // Start just after an interval begins, so the second read falls inside the same one.
    let into = millis(std::time::SystemTime::now()) % 2000;
    std::thread::sleep(Duration::from_millis(2000 - into + 100));
    let (status, tag, before) = view(&w, "stats", "none");
    assert_eq!(status, 200);
    let week = &before["stats"]["week"];
    assert_eq!(week["waits"].as_array().unwrap().len(), 2, "{week}");
    assert_eq!(week["open"]["count"], 1);
    assert_eq!(view(&w, "stats", &tag).0, 304);
    assert_eq!(view(&w, "board", &board).0, 304);
    let after = until("the first wait to leave the week", || {
        std::thread::sleep(Duration::from_millis(500));
        let (status, _, after) = view(&w, "stats", &tag);
        (status == 200 && after["stats"]["week"]["waits"].as_array().unwrap().len() == 1)
            .then_some(after)
    });
    let later = &after["stats"]["week"];
    assert_eq!(later["open"]["count"], 1);
    assert!(
        later["open"]["seconds"].as_u64().unwrap() > week["open"]["seconds"].as_u64().unwrap(),
        "{week} {later}"
    );
    assert_eq!(later["waits"][0]["end"], "open");
    assert_eq!(view(&w, "board", &board).0, 304);
    journal.execute_batch("ROLLBACK").unwrap();
}
