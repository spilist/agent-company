use super::Workspace;
use serde_json::{Value, json};
use std::{
    process::Command,
    time::{Duration, Instant},
};

const TITLES: [&str; 2] = ["first check", "second check"];

fn register(w: &Workspace, id: &str) {
    w.apply(id,"commander",json!({"operation":"register","session":id,"engine":"watch","provider_session":format!("fixture-{id}"),"label":id}));
    let key = Command::new(env!("CARGO_BIN_EXE_ac"))
        .args(["workspace", "key"])
        .arg(&w.store)
        .arg(id)
        .output()
        .unwrap();
    assert!(key.status.success());
}

/// A whole-set report; `valid` seconds of validity, three to become an outage, four to settle.
fn observe(w: &Workspace, key: &str, reporter: &str, subjects: &[&str], valid: u64) {
    let readings: Vec<Value> = subjects
        .iter()
        .map(|subject| json!({"subject":subject,"level":"ok","summary":"fine"}))
        .collect();
    w.apply(key,reporter,json!({"operation":"observe","valid_seconds":valid,"unknown_seconds":3,"settle_seconds":4,"readings":readings}));
}

fn rows(w: &Workspace, reporter: &str) -> Vec<Value> {
    w.show()["conditions"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| c["session"] == reporter)
        .map(|c| json!({"subject":c["subject"],"level":c["level"],"stale":c["stale"],"since":c["since"],"observed_at":c["observed_at"],"report_sequence":c["report_sequence"],"occurrence":c["occurrence"]["kind"]}))
        .collect()
}

fn stored(w: &Workspace, query: &str) -> i64 {
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    db.busy_timeout(Duration::from_secs(10)).unwrap();
    db.query_row(query, [], |r| r.get(0)).unwrap()
}

fn until(what: &str, done: impl Fn() -> bool) {
    let started = Instant::now();
    while !done() {
        assert!(
            started.elapsed() < Duration::from_secs(30),
            "timed out waiting until {what}"
        );
        std::thread::sleep(Duration::from_millis(150));
    }
}

fn controller_posts(w: &Workspace) -> Vec<String> {
    w.show()["comments"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| c["actor"] == "controller")
        .map(|c| c["body"].as_str().unwrap().to_owned())
        .collect()
}

fn end(reporter: &str, report: &Value, reason: &str) -> Value {
    json!({"operation":"end_reporter","reporter":reporter,"observed_at":report["observed_at"],"report_sequence":report["report_sequence"],"reason":reason})
}

/// Main ends one stopped reporter by its last report. A reporter with the same titles
/// and a silent reporter nobody named are untouched; the ending is refused once a later report has
/// arrived, a later report stands, and the record of the outage and of who ended it remains.
#[test]
fn an_ended_reporter_leaves_only_its_named_report_and_a_later_one_stands() {
    let mut w = Workspace::new();
    for id in ["gone", "daily", "quiet", "told"] {
        register(&w, id);
    }
    w.open();
    let source = w.show()["comments"][0]["source"].clone();
    w.apply("company-manage","commander",json!({"operation":"grant","session":"worker-a","scope":{"kind":"company"},"capabilities":["manage"],"source":source,"reason":"Fixture main manages the workspace"}));
    w.apply("task-manage","commander",json!({"operation":"grant","session":"worker-b","scope":{"kind":"target","key":"task:ws-request-task"},"capabilities":["manage"],"source":source,"reason":"Fixture worker manages one task"}));
    observe(&w, "gone-1", "gone", &TITLES, 1);
    observe(&w, "daily-1", "daily", &TITLES, 600);
    observe(&w, "quiet-1", "quiet", &["probe"], 1);
    observe(&w, "told-1", "told", &["probe"], 1);
    let open =
        "SELECT COUNT(*) FROM workspace_occurrences WHERE kind='outage' AND ended_at IS NULL";
    until("the three silent reporters have an outage", || {
        stored(&w, open) == 3
    });
    // Main has no conversation yet, so no outage has been told.
    assert!(controller_posts(&w).is_empty());
    let daily = rows(&w, "daily");
    let quiet = rows(&w, "quiet");
    let last = rows(&w, "gone")[0].clone();
    let reason = "Ended by main in comment reply-1: the worker that reported it stopped";

    // Only a session that manages the whole workspace may end a reporter, only for the version of
    // its last report, only one that still has readings, and only with a one-line reason.
    w.reject("no-manage", "daily", end("gone", &last, reason));
    w.reject("task-manage-end", "worker-b", end("gone", &last, reason));
    let mut wrong = end("gone", &last, reason);
    wrong["observed_at"] = json!("2020-01-01T00:00:00.000Z");
    w.reject("wrong-time", "worker-a", wrong);
    let mut legacy = end("gone", &last, reason);
    legacy.as_object_mut().unwrap().remove("report_sequence");
    w.reject("time-only", "worker-a", legacy);
    w.reject("nobody", "worker-a", end("nobody", &last, reason));
    w.reject("two-lines", "worker-a", end("gone", &last, "one\ntwo"));
    assert_eq!(rows(&w, "gone").len(), 2);

    let receipt = w.apply("end-gone", "worker-a", end("gone", &last, reason));
    let result = &receipt["result"];
    assert_eq!(receipt["actor"], "worker-a");
    assert_eq!(result["reason"], reason);
    assert_eq!(result["report_sequence"], last["report_sequence"]);
    assert_eq!(result["removed"], json!(TITLES));
    assert_eq!(result["ended"].as_array().unwrap().len(), 1, "{result}");
    assert_eq!(result["ended"][0]["kind"], "outage");
    assert!(rows(&w, "gone").is_empty());
    assert_eq!(rows(&w, "daily"), daily);
    assert_eq!(rows(&w, "quiet"), quiet);
    assert_eq!(quiet[0]["occurrence"], "outage");
    // The outage stays recorded and counted, ended, and the reporter's reports stay stored.
    assert_eq!(
        stored(
            &w,
            "SELECT COUNT(*) FROM workspace_occurrences WHERE kind='outage' AND source='gone' AND ended_at IS NOT NULL"
        ),
        1
    );
    assert_eq!(w.show()["occurrences"]["outages"], 3);
    assert_eq!(
        stored(
            &w,
            "SELECT COUNT(*) FROM workspace_requests WHERE json_extract(request,'$.actor')='gone'"
        ),
        1
    );

    // Once main has a conversation the silent reporters still shown are told, the ended one never.
    w.apply("main-intent","commander",json!({"operation":"discuss","target":{"kind":"main"},"body":"Main owns what nobody else does.","session":null}));
    w.apply("commission","commander",json!({"operation":"commission","role":"main","sessions":["worker-a"],"scope":{"kind":"company"},"capabilities":["manage"],"source":source,"reason":"Fixture main"}));
    w.apply("bind-main","worker-a",json!({"operation":"bind","commission":"commission","generation":0,"session":"worker-a","reason":"Fixture main binding","evidence":[{"reference":"fixture","observation":"The session is registered."}]}));
    until("the two shown outages are told", || {
        controller_posts(&w).len() == 2
    });
    std::thread::sleep(Duration::from_secs(2));
    let posts = controller_posts(&w);
    assert_eq!(posts.len(), 2);
    assert!(
        posts.iter().all(|post| !post.contains("Reporter gone")),
        "{posts:?}"
    );
    // Ending an outage that main was already told ends it and posts nothing more.
    let told = rows(&w, "told")[0].clone();
    let ended = w.apply("end-told", "worker-a", end("told", &told, reason));
    assert_eq!(ended["result"]["ended"][0]["kind"], "outage");
    assert!(rows(&w, "told").is_empty());
    std::thread::sleep(Duration::from_secs(2));
    assert_eq!(controller_posts(&w), posts);

    // A later report stands. Replaying the ending replays its receipt and removes nothing, a new
    // ending of the old time is refused, and a restarted controller keeps all of it.
    observe(&w, "gone-2", "gone", &TITLES, 600);
    let second = rows(&w, "gone");
    assert_eq!(second.len(), 2);
    assert_eq!(second[0]["stale"], false);
    w.reject("end-gone-again", "worker-a", end("gone", &last, reason));

    // Force the two identical observations to share a millisecond on the board.
    observe(&w, "gone-3", "gone", &TITLES, 600);
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    assert_eq!(
        db.execute(
            "UPDATE workspace_readings SET observed_at=?1 WHERE source='gone'",
            [second[0]["observed_at"].as_str().unwrap()]
        )
        .unwrap(),
        2
    );
    let current = rows(&w, "gone");
    let sequence = stored(
        &w,
        "SELECT sequence FROM workspace_requests WHERE key='gone-3'",
    );
    let mut expected = second.clone();
    for row in &mut expected {
        assert_ne!(row["report_sequence"], sequence);
        row["report_sequence"] = json!(sequence);
    }
    assert_eq!(current, expected);
    let stale = end("gone", &second[0], reason);
    w.reject("collision", "worker-a", stale.clone());
    assert_eq!(rows(&w, "gone"), current);
    w.stop();
    db.execute_batch("DROP INDEX workspace_observe_by_actor")
        .unwrap();
    w.start();
    w.reject("collision", "worker-a", stale);
    let replay = w.apply("end-gone", "worker-a", end("gone", &last, reason));
    assert_eq!(replay["result"], receipt["result"]);
    assert_eq!(rows(&w, "gone"), current);
    assert_eq!(rows(&w, "daily"), daily);
    assert_eq!(stored(&w, open), 1);

    // The silent reporter nobody named still recovers the ordinary way.
    let started = Instant::now();
    let mut round = 0;
    while stored(&w, open) == 1 {
        assert!(
            started.elapsed() < Duration::from_secs(30),
            "the unnamed outage never ended"
        );
        round += 1;
        observe(&w, &format!("quiet-back-{round}"), "quiet", &["probe"], 5);
        std::thread::sleep(Duration::from_millis(300));
    }
    assert_eq!(controller_posts(&w), posts);
}
