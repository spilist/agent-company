use super::{Attempt, Delivery};
use rusqlite::Connection;
use serde_json::json;

#[test]
fn schema_12_keeps_every_stored_attempt_readable_with_its_old_record() {
    let db = Connection::open_in_memory().unwrap();
    db.execute_batch(concat!(
        "PRAGMA foreign_keys = OFF;",
        include_str!("../schema.sql")
    ))
    .unwrap();
    let document = json!({"id":"d","session":"s","provider_session":"p","thread":"t","generation":2,"messages":[{"id":"m","digest":"x"}],"digest":"batch","created_at":"2026-12-05T00:00:00.000Z"}).to_string();
    db.execute_batch(&format!(
        "INSERT INTO workspace_deliveries VALUES ('read','t','s',2,'{document}','received','native-1','2026-12-05T00:00:01.000Z','2026-12-05T00:00:02.000Z',NULL,NULL);
         INSERT INTO workspace_deliveries VALUES ('old','t','s',1,'{document}','stale',NULL,NULL,NULL,'gone','{{\"a\":1}}');
         INSERT INTO workspace_connectors VALUES ('s','{{}}');"
    ))
    .unwrap();
    db.execute_batch(include_str!("../overlord.sql")).unwrap();
    let rows: Vec<Attempt> = db
        .prepare("SELECT document,sent_at,seen_at FROM workspace_deliveries ORDER BY rowid")
        .unwrap()
        .query_map([], |r| {
            Ok(Attempt {
                delivery: serde_json::from_str::<Delivery>(&r.get::<_, String>(0)?).unwrap(),
                sent_at: r.get(1)?,
                seen_at: r.get(2)?,
            })
        })
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap();
    assert_eq!(
        serde_json::to_value(&rows).unwrap(),
        json!([
            {"id":"d","session":"s","provider_session":"p","thread":"t","generation":2,"messages":[{"id":"m","digest":"x"}],
             "legacy":{"phase":"received","native_id":"native-1","problem":null,"recovery":null},
             "sent_at":"2026-12-05T00:00:01.000Z","seen_at":"2026-12-05T00:00:02.000Z"},
            {"id":"d","session":"s","provider_session":"p","thread":"t","generation":2,"messages":[{"id":"m","digest":"x"}],
             "legacy":{"phase":"stale","native_id":null,"problem":"gone","recovery":{"a":1}},
             "sent_at":"2026-12-05T00:00:00.000Z","seen_at":null}
        ])
    );
    let left: i64 = db
        .query_row("SELECT COUNT(*) FROM workspace_receivers", [], |r| r.get(0))
        .unwrap();
    assert_eq!(left, 0);
    assert_eq!(
        db.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        12
    );
}
