use super::undo::undo_failed_problem;
use super::{
    Attempt, Delivery, UNREAD, Unread, WATCHED, main_history::loaded as history_loaded, rules,
    unseen,
};
use rusqlite::Connection;
use serde_json::json;

#[test]
fn schema_12_keeps_every_stored_attempt_readable_and_an_unseen_age_is_whole_seconds() {
    let db = Connection::open_in_memory().unwrap();
    let old = concat!("PRAGMA foreign_keys = OFF;", include_str!("../schema.sql"));
    db.execute_batch(old).unwrap();
    let document = json!({"id":"d","session":"s","provider_session":"p","thread":"t","generation":2,"messages":[{"id":"m","digest":"x"}],"digest":"batch","created_at":"2026-12-05T00:00:00.000Z"}).to_string();
    db.execute_batch(&format!(
        "INSERT INTO workspace_deliveries VALUES ('read','t','s',2,'{document}','received','native-1','2026-12-05T00:00:01.000Z','2026-12-05T00:00:02.000Z',NULL,NULL);
         INSERT INTO workspace_deliveries VALUES ('old','t','s',1,'{document}','stale',NULL,NULL,NULL,'gone',NULL);
         INSERT INTO workspace_connectors VALUES ('s','{{}}');"
    ))
    .unwrap();
    db.execute_batch(include_str!("../overlord.sql")).unwrap();
    db.execute_batch(include_str!("../nudge.sql")).unwrap();
    let mut rows = db
        .prepare("SELECT document,sent_at,seen_at,problem FROM workspace_deliveries ORDER BY rowid")
        .unwrap();
    let rows: Vec<Attempt> = rows
        .query_map([], |r| {
            let delivery = serde_json::from_str::<Delivery>(&r.get::<_, String>(0)?).unwrap();
            Ok(Attempt {
                delivery,
                sent_at: r.get(1)?,
                seen_at: r.get(2)?,
                problem: r.get(3)?,
            })
        })
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap();
    let kept = json!({"id":"d","session":"s","provider_session":"p","thread":"t","generation":2,"messages":[{"id":"m","digest":"x"}]});
    let mut read = kept.clone();
    read["sent_at"] = json!("2026-12-05T00:00:01.000Z");
    read["seen_at"] = json!("2026-12-05T00:00:02.000Z");
    let mut stale = kept;
    stale["sent_at"] = json!("2026-12-05T00:00:00.000Z");
    stale["seen_at"] = json!(null);
    assert_eq!(serde_json::to_value(&rows).unwrap(), json!([read, stale]));
    let tables: i64 = db.query_row("SELECT (SELECT COUNT(*) FROM workspace_receivers)+(SELECT COUNT(*) FROM sqlite_schema WHERE name='workspace_delivery_requests')", [], |r| r.get(0)).unwrap();
    assert_eq!(tables, 0);
    db.execute("UPDATE workspace_deliveries SET sent_at=strftime('%Y-%m-%dT%H:%M:%fZ','now','-29.5 seconds') WHERE id='old'", []).unwrap();
    assert_eq!(unseen(&db, "s").unwrap(), [29]);
    db.execute("INSERT INTO workspace_nudges VALUES ('t','s','f','attempt',strftime('%Y-%m-%dT%H:%M:%fZ','now'))", []).unwrap();
    let ages = unseen(&db, "s").unwrap();
    assert_eq!(ages.len(), 2, "reminders share the ordinary delivery fence");
    assert!(super::generated::occupied(&ages));
    let count = format!("SELECT COUNT(*) {WATCHED}");
    let watched = || db.query_row(&count, [], |r| r.get::<_, i64>(0)).unwrap();
    assert_eq!(watched(), 1, "the latest unseen attempt of a session");
    let handed =
        "UPDATE workspace_deliveries SET document=json_set(document,'$.hook',json('true'))";
    db.execute(handed, []).unwrap();
    assert_eq!(watched(), 0, "a handed attempt is not watched");
}

#[test]
fn an_undone_refusal_is_worded_not_delivered_without_a_delivered_prefix() {
    let problem = undo_failed_problem("database is locked");
    assert!(
        problem.starts_with("Not delivered: "),
        "words stay outside Delivered"
    );
    assert_eq!(
        problem,
        "Not delivered: the refusal could not be taken back (database is locked)"
    );
}

#[test]
fn history_loads_once_per_connection_and_reuses_it_on_the_same_connection() {
    let db = Connection::open_in_memory().unwrap();
    db.execute_batch(
        "CREATE TABLE workspace_requests(sequence INTEGER PRIMARY KEY, key TEXT NOT NULL UNIQUE, request TEXT NOT NULL CHECK (json_valid(request)), receipt TEXT NOT NULL CHECK (json_valid(receipt))) STRICT;",
    )
    .unwrap();
    db.execute(
        "INSERT INTO workspace_requests(key, request, receipt) VALUES ('bind-old', '{\"command\":{\"operation\":\"bind\",\"commission\":\"main-old\",\"session\":\"worker-c\"}}', '{}'), ('bind-new', '{\"command\":{\"operation\":\"bind\",\"commission\":\"main-new\",\"session\":\"worker-e\"}}', '{}'), ('revoke-old', '{\"command\":{\"operation\":\"revoke_commission\",\"commission\":\"main-old\"}}', '{}'), ('filler', '{\"command\":{\"operation\":\"comment\",\"thread\":\"t\",\"body\":\"filler\"}}', '{}')",
        [],
    )
    .unwrap();
    assert!(
        !history_loaded(&db).unwrap(),
        "no history before the first scan"
    );
    rules(&db).unwrap();
    assert!(
        history_loaded(&db).unwrap(),
        "history is loaded by the first scan"
    );
    let binds: i64 = db
        .query_row("SELECT COUNT(*) FROM main_binds", [], |r| r.get(0))
        .unwrap();
    assert_eq!(binds, 2, "the scan copies every bind once");
    let revokes: i64 = db
        .query_row("SELECT COUNT(*) FROM main_revokes", [], |r| r.get(0))
        .unwrap();
    assert_eq!(revokes, 1, "the scan copies every revoke once");
    let changes = db.total_changes();
    rules(&db).unwrap();
    assert_eq!(
        db.total_changes(),
        changes,
        "a second scan on the same connection does not refill the history"
    );
    // A fresh connection has its own TEMP tables and fills again.
    let other = Connection::open_in_memory().unwrap();
    other.execute_batch(
        "CREATE TABLE workspace_requests(sequence INTEGER PRIMARY KEY, key TEXT NOT NULL UNIQUE, request TEXT NOT NULL CHECK (json_valid(request)), receipt TEXT NOT NULL CHECK (json_valid(receipt))) STRICT;",
    )
    .unwrap();
    other.execute(
        "INSERT INTO workspace_requests(key, request, receipt) VALUES ('bind-old', '{\"command\":{\"operation\":\"bind\",\"commission\":\"main-old\",\"session\":\"worker-c\"}}', '{}')",
        [],
    )
    .unwrap();
    assert!(
        !history_loaded(&other).unwrap(),
        "a second connection does not inherit the first connection's history"
    );
    rules(&other).unwrap();
    assert!(history_loaded(&other).unwrap());
}

#[test]
fn unread_reads_binds_from_the_once_loaded_history_not_from_per_row_request_scans() {
    // The 3b8e549 regression walked workspace_requests once per comment (and
    // once per answer) to find binds and revocations. The scan below must
    // share the one TEMP history; restoring the per-row request scans fails
    // this even on hosts where wall time is too noisy to tell.
    assert!(
        UNREAD.contains("FROM main_binds"),
        "bind lookups use the shared history"
    );
    assert!(
        UNREAD.contains("FROM main_revokes"),
        "revoke lookups use the shared history"
    );
    let key_lookups = UNREAD
        .matches("SELECT sequence FROM workspace_requests WHERE key=")
        .count();
    assert_eq!(
        key_lookups, 4,
        "only the indexed key lookups touch the request log: {UNREAD}"
    );
    for scan in [
        "FROM workspace_requests b JOIN",
        "FROM workspace_requests b2 WHERE",
        "FROM workspace_requests revoked WHERE",
        "FROM workspace_requests r WHERE",
    ] {
        assert!(
            !UNREAD.contains(scan),
            "no per-row request-log scan {scan:?}: {UNREAD}"
        );
    }
}

#[test]
fn an_unread_row_whose_latest_amendment_cannot_be_read_fails_instead_of_typing_the_original() {
    let db = Connection::open_in_memory().unwrap();
    let read = |latest: &str| {
        let row = format!("SELECT 'm','digest','a','at','codex','{{}}','Original',1,0,{latest}");
        db.query_row(&row, [], Unread::read)
            .map(|unread| unread.body)
    };
    assert_eq!(read("NULL").unwrap(), "Original");
    let amended = "json_array(3,'Amended','later','then')";
    assert_eq!(read(amended).unwrap(), "Amended");
    assert!(read("'[3'").is_err());
    assert!(read("json_array('three','Amended','later','then')").is_err());
}
