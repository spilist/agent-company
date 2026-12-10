use super::{Attempt, Delivery, Unread, WATCHED, unseen};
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
fn an_unread_row_whose_latest_amendment_cannot_be_read_fails_instead_of_typing_the_original() {
    let db = Connection::open_in_memory().unwrap();
    let read = |latest: &str| {
        let row = format!("SELECT 'm','digest','a','at','codex','{{}}','Original',1,0,{latest},0");
        db.query_row(&row, [], Unread::read)
            .map(|unread| unread.body)
    };
    assert_eq!(read("NULL").unwrap(), "Original");
    let amended = "json_array(3,'Amended','later','then')";
    assert_eq!(read(amended).unwrap(), "Amended");
    assert!(read("'[3'").is_err());
    assert!(read("json_array('three','Amended','later','then')").is_err());
}

#[test]
fn refusal_preserves_the_same_version_acknowledged_by_hand_after_reservation() {
    let mut db = Connection::open_in_memory().unwrap();
    db.execute_batch("CREATE TABLE workspace_deliveries(id TEXT PRIMARY KEY,session TEXT,document TEXT,sent_at TEXT,seen_at TEXT); CREATE TABLE workspace_comments(id TEXT,digest TEXT); CREATE TABLE workspace_amendments(sequence INTEGER,comment TEXT,digest TEXT); CREATE TABLE workspace_acknowledgements(session TEXT,comment TEXT,amendment INTEGER,recorded_at TEXT); INSERT INTO workspace_amendments VALUES(1,'m','v1'); INSERT INTO workspace_acknowledgements VALUES('s','m',1,'2026-01-01T00:00:01Z');").unwrap();
    let doc = json!({"id":"d","session":"s","provider_session":"p","thread":"t","generation":1,"messages":[{"id":"m","digest":"v1"}]}).to_string();
    db.execute(
        "INSERT INTO workspace_deliveries VALUES('d','s',?1,'2026-01-01T00:00:01Z',NULL)",
        [&doc],
    )
    .unwrap();
    crate::workspace::amendments::mark_hand_ack(&db, "s", "m", "v0").unwrap();
    let unchanged: String = db
        .query_row("SELECT document FROM workspace_deliveries", [], |r| {
            r.get(0)
        })
        .unwrap();
    assert_eq!(
        unchanged, doc,
        "an acknowledgement for another version adds no marker"
    );
    crate::workspace::amendments::mark_hand_ack(&db, "s", "m", "v1").unwrap();
    super::undo(&mut db, "s", "d").unwrap();
    assert_eq!(super::held(&db, "s", "m").unwrap(), Some(1));
    assert_eq!(
        db.query_row("SELECT COUNT(*) FROM workspace_deliveries", [], |r| r
            .get::<_, i64>(0))
            .unwrap(),
        0
    );
}
