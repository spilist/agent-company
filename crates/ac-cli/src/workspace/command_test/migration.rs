use super::Workspace;
use rusqlite::{Connection, params_from_iter, types::Value as SqlValue};
use serde_json::{Value, json};
use std::{fs, path::Path};

const DROP_FOLLOWUPS: &str = "DROP TABLE IF EXISTS workspace_terminal_followup_compacted_ack; DROP TABLE IF EXISTS workspace_terminal_followup_compacted; DROP TABLE IF EXISTS workspace_terminal_followup_receivers; DROP TABLE IF EXISTS workspace_terminal_followup_heads; DROP TABLE IF EXISTS workspace_terminal_followup_overflow_ack; DROP TABLE IF EXISTS workspace_terminal_followup_overflow; DROP TABLE IF EXISTS workspace_terminal_followups;";
const DROP_RETIREMENT: &str = "DROP TABLE IF EXISTS workspace_retired_tool_sessions;";

fn prepare_downgrade(w: &mut Workspace) -> Connection {
    w.stop();
    let db = Connection::open(w.store.join("journal.sqlite3")).unwrap();
    db.execute_batch(DROP_FOLLOWUPS).unwrap();
    db.execute_batch(DROP_RETIREMENT).unwrap();
    db
}

fn downgrade(w: &mut Workspace, sql: &str) {
    let db = prepare_downgrade(w);
    db.execute_batch(sql).unwrap();
    drop(db);
    w.start();
}

pub(super) fn upgrade_from_15(w: &mut Workspace) {
    downgrade(
        w,
        "DROP TABLE workspace_nudges; DROP TABLE workspace_returns; PRAGMA user_version=15;",
    );
}

fn migrate_fixture(downgrade: &str) -> Workspace {
    let mut w = Workspace::empty();
    w.start();
    self::downgrade(&mut w, downgrade);
    w
}

fn open_upgraded(w: &mut Workspace) -> Connection {
    w.start();
    let db = Connection::open(w.store.join("journal.sqlite3")).unwrap();
    assert_eq!(
        db.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        28
    );
    db
}

fn stopped_fixture() -> (Workspace, Connection) {
    let mut w = Workspace::empty();
    w.start();
    w.stop();
    let db = Connection::open(w.store.join("journal.sqlite3")).unwrap();
    (w, db)
}

#[test]
fn schema16_upgrade_adds_promises_without_losing_main_tables() {
    let w = migrate_fixture(
        "DROP TABLE workspace_schedule_runs; DROP TABLE workspace_schedules; DROP TABLE workspace_nudges; DROP TABLE workspace_message_outcomes; DROP TABLE workspace_promises; DROP TABLE workspace_wiki_dismissals; DROP INDEX workspace_comment_reports; ALTER TABLE workspace_comments DROP COLUMN report_commit; ALTER TABLE workspace_comments DROP COLUMN report; PRAGMA user_version=16;",
    );
    let db = Connection::open(w.store.join("journal.sqlite3")).unwrap();
    assert_eq!(
        db.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        28
    );
    for table in [
        "workspace_returns",
        "workspace_repositories",
        "workspace_promises",
        "workspace_message_outcomes",
    ] {
        assert_eq!(
            db.query_row(
                "SELECT count(*) FROM sqlite_master WHERE type='table' AND name=?1",
                [table],
                |r| r.get::<_, i64>(0)
            )
            .unwrap(),
            1,
            "{table}"
        );
    }
    assert_eq!(w.show()["promises"], json!([]));
}

fn fixture(root: &Path, input: &Value) {
    fs::create_dir_all(root).unwrap();
    let db = Connection::open(root.join("journal.sqlite3")).unwrap();
    for sql in [
        include_str!("../../journal/schema.sql"),
        include_str!("../schema.sql"),
        include_str!("../wiki/schema.sql"),
    ] {
        db.execute_batch(sql).unwrap();
    }
    for (table, content) in input["tables"].as_object().unwrap() {
        let columns = content["columns"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap())
            .collect::<Vec<_>>();
        let sql = format!(
            "INSERT INTO {table}({}) VALUES ({})",
            columns.join(","),
            vec!["?"; columns.len()].join(",")
        );
        for row in content["rows"].as_array().unwrap() {
            // The fixture rows are written in the final table shape; columns a
            // later migration adds are not present when the old table is made.
            let values = row
                .as_array()
                .unwrap()
                .iter()
                .take(columns.len())
                .map(|v| match v {
                    Value::String(s) => SqlValue::Text(s.clone()),
                    Value::Number(n) => SqlValue::Integer(n.as_i64().unwrap()),
                    Value::Null => SqlValue::Null,
                    _ => panic!("Unexpected fixture cell"),
                });
            db.execute(&sql, params_from_iter(values)).unwrap();
        }
    }
    for (path, content) in input["files"].as_object().unwrap() {
        let path = root.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content.as_str().unwrap()).unwrap();
    }
}
fn rows(db: &Connection, table: &str) -> Value {
    let mut statement = db
        .prepare(&format!("SELECT * FROM {table} ORDER BY rowid"))
        .unwrap();
    let count = statement.column_count();
    json!(
        statement
            .query_map([], |row| Ok((0..count)
                .map(|i| match row.get::<_, SqlValue>(i).unwrap() {
                    SqlValue::Null => Value::Null,
                    SqlValue::Integer(i) => json!(i),
                    SqlValue::Text(s) => json!(s),
                    _ => panic!("Unexpected stored cell"),
                })
                .collect::<Vec<_>>()))
            .unwrap()
            .collect::<rusqlite::Result<Vec<_>>>()
            .unwrap()
    )
}
#[test]
fn schema3_migration_and_restore_preserve_original_bytes_and_reconcile_pending_legacy_attempts() {
    let input: Value = serde_json::from_str(include_str!("../fixtures/schema3.json")).unwrap();
    let mut original = Workspace::empty();
    fixture(&original.store, &input);
    let backup = original.directory.path().join("schema3-backup.sqlite3");
    let db = Connection::open(original.store.join("journal.sqlite3")).unwrap();
    db.execute("VACUUM INTO ?1", [backup.to_str().unwrap()])
        .unwrap();
    drop(db);
    let mut restored = Workspace::empty();
    fs::create_dir_all(&restored.store).unwrap();
    fs::copy(&backup, restored.store.join("journal.sqlite3")).unwrap();
    for (path, content) in input["files"].as_object().unwrap() {
        let path = restored.store.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content.as_str().unwrap()).unwrap();
    }
    for w in [&mut original, &mut restored] {
        let db = open_upgraded(w);
        for table in [
            "missions",
            "tasks",
            "journal",
            "workspace_sessions",
            "workspace_comments",
            "workspace_acknowledgements",
            "workspace_requests",
            "workspace_proposals",
            "workspace_wiki_heads",
        ] {
            assert_eq!(
                rows(&db, table),
                input["tables"][table]["rows"],
                "{table} must retain the exact original field bytes"
            );
        }
        let old = input["tables"]["workspace_publications"]["rows"]
            .as_array()
            .unwrap();
        let migrated = rows(&db, "workspace_publications");
        assert_eq!(migrated[0], old[0]);
        assert_eq!(migrated[1][5], old[1][5]); // immutable prepared document
        assert_eq!(migrated[1][4], "superseded");
        let view = w.show();
        assert_eq!(view["promises"], json!([]));
        assert_eq!(view["message_outcomes"], json!([]));
        assert_eq!(view["grants"], json!([]));
        assert_eq!(view["journal"]["tasks"].as_array().unwrap().len(), 2);
        let unrouted = view["threads"]
            .as_array()
            .unwrap()
            .iter()
            .find(|t| t["id"] == "legacy-unrouted")
            .unwrap();
        assert_eq!(unrouted["session"], Value::Null);
        assert!(
            view["wiki"]["proposals"]
                .as_array()
                .unwrap()
                .iter()
                .all(|p| p["basis"].is_null() && p["current"] == false)
        );
        assert!(
            view["wiki"]["publications"]
                .as_array()
                .unwrap()
                .iter()
                .all(|p| p["basis"].is_null() && p["current"] == false)
        );
        assert_eq!(view["comments"][0]["mark"], "uncovered");
        let thread = view["threads"]
            .as_array()
            .unwrap()
            .iter()
            .find(|t| t["id"] == "ws-original-task")
            .unwrap();
        let proposal=w.apply("evidenced-proposal","commander",json!({"operation":"propose","thread":"ws-original-task","basis":thread["basis"],"title":"Current evidenced conclusion","markdown":"The complete original prefix is now explicitly considered.","critique":{"required":0,"reason":"Routine migration qualification fixture.","exception":null}}));
        w.apply("evidenced-adoption","commander",json!({"operation":"publish","thread":"ws-original-task","proposal":"evidenced-proposal","digest":proposal["result"]["digest"]}));
        assert!(
            w.show()["wiki"]["publications"]
                .as_array()
                .unwrap()
                .iter()
                .any(|p| p["id"] == "evidenced-adoption" && p["current"] == true)
        );
        for (path, content) in input["files"].as_object().unwrap() {
            assert_eq!(
                fs::read(w.store.join(path)).unwrap(),
                content.as_str().unwrap().as_bytes()
            );
        }
    }
}

#[test]
fn schema18_upgrade_creates_nudge_reservations() {
    let w = migrate_fixture(
        "ALTER TABLE workspace_promises DROP COLUMN outcome_kind; ALTER TABLE workspace_promises DROP COLUMN outcome_reference; ALTER TABLE workspace_promises DROP COLUMN outcome_phase; ALTER TABLE workspace_promises DROP COLUMN notified_at; DROP TABLE workspace_schedule_runs; DROP TABLE workspace_schedules; DROP TABLE workspace_nudges; DROP TABLE workspace_wiki_dismissals; DROP INDEX workspace_comment_reports; ALTER TABLE workspace_comments DROP COLUMN report_commit; ALTER TABLE workspace_comments DROP COLUMN report; PRAGMA user_version=18;",
    );
    let db = Connection::open(w.store.join("journal.sqlite3")).unwrap();
    assert_eq!(
        db.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        28
    );
    assert_eq!(
        db.query_row("SELECT count(*) FROM workspace_nudges", [], |r| r
            .get::<_, i64>(0))
            .unwrap(),
        0
    );
}

#[test]
fn schema19_upgrade_creates_partition_history() {
    let w = migrate_fixture(
        "ALTER TABLE workspace_promises DROP COLUMN outcome_kind; ALTER TABLE workspace_promises DROP COLUMN outcome_reference; ALTER TABLE workspace_promises DROP COLUMN outcome_phase; ALTER TABLE workspace_promises DROP COLUMN notified_at; DROP TABLE workspace_schedule_runs; DROP TABLE workspace_schedules; DROP TABLE workspace_partitions; DROP TABLE workspace_wiki_dismissals; DROP INDEX workspace_comment_reports; ALTER TABLE workspace_comments DROP COLUMN report_commit; ALTER TABLE workspace_comments DROP COLUMN report; PRAGMA user_version=19;",
    );
    let db = Connection::open(w.store.join("journal.sqlite3")).unwrap();
    assert_eq!(
        db.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        28
    );
    assert_eq!(
        db.query_row("SELECT count(*) FROM workspace_partitions", [], |r| r
            .get::<_, i64>(0))
            .unwrap(),
        0
    );
}

#[test]
fn schema20_upgrade_adds_terminal_opening_history() {
    let w = migrate_fixture(
        "ALTER TABLE workspace_promises DROP COLUMN outcome_kind; ALTER TABLE workspace_promises DROP COLUMN outcome_reference; ALTER TABLE workspace_promises DROP COLUMN outcome_phase; ALTER TABLE workspace_promises DROP COLUMN notified_at; DROP TABLE workspace_schedule_runs; DROP TABLE workspace_schedules; DROP TABLE workspace_terminal_openings; DROP TABLE workspace_wiki_dismissals; DROP INDEX workspace_comment_reports; ALTER TABLE workspace_comments DROP COLUMN report_commit; ALTER TABLE workspace_comments DROP COLUMN report; PRAGMA user_version=20;",
    );
    let db = Connection::open(w.store.join("journal.sqlite3")).unwrap();
    assert_eq!(
        db.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        28
    );
    assert_eq!(
        db.query_row(
            "SELECT count(*) FROM workspace_terminal_openings",
            [],
            |r| r.get::<_, i64>(0)
        )
        .unwrap(),
        0
    );
}

#[test]
fn schema21_upgrade_anchors_comments_to_reports() {
    let w = migrate_fixture(
        "ALTER TABLE workspace_promises DROP COLUMN outcome_kind; ALTER TABLE workspace_promises DROP COLUMN outcome_reference; ALTER TABLE workspace_promises DROP COLUMN outcome_phase; ALTER TABLE workspace_promises DROP COLUMN notified_at; DROP TABLE workspace_schedule_runs; DROP TABLE workspace_schedules; DROP TABLE workspace_wiki_dismissals; DROP INDEX workspace_comment_reports; ALTER TABLE workspace_comments DROP COLUMN report_commit; ALTER TABLE workspace_comments DROP COLUMN report; PRAGMA user_version=21;",
    );
    let db = Connection::open(w.store.join("journal.sqlite3")).unwrap();
    assert_eq!(
        db.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        26
    );
    for column in ["report", "report_commit"] {
        let found: i64 = db
            .query_row(
                "SELECT count(*) FROM pragma_table_info('workspace_comments') WHERE name=?1",
                [column],
                |r| r.get::<_, i64>(0),
            )
            .unwrap();
        assert_eq!(found, 1, "{column}");
    }
    assert_eq!(w.show()["comments"], json!([]));
}

#[test]
fn schema24_upgrade_adds_wiki_dismissals() {
    let w = migrate_fixture(
        "ALTER TABLE workspace_promises DROP COLUMN outcome_kind; ALTER TABLE workspace_promises DROP COLUMN outcome_reference; ALTER TABLE workspace_promises DROP COLUMN outcome_phase; ALTER TABLE workspace_promises DROP COLUMN notified_at; DROP TABLE workspace_wiki_dismissals; PRAGMA user_version=24;",
    );
    let db = Connection::open(w.store.join("journal.sqlite3")).unwrap();
    assert_eq!(
        db.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        26
    );
    assert_eq!(
        db.query_row("SELECT count(*) FROM workspace_wiki_dismissals", [], |r| {
            r.get::<_, i64>(0)
        })
        .unwrap(),
        0
    );
}

#[test]
fn schema25_upgrade_adds_promise_outcomes() {
    let w = migrate_fixture(
        "ALTER TABLE workspace_promises DROP COLUMN outcome_kind; ALTER TABLE workspace_promises DROP COLUMN outcome_reference; ALTER TABLE workspace_promises DROP COLUMN outcome_phase; ALTER TABLE workspace_promises DROP COLUMN notified_at; PRAGMA user_version=25;",
    );
    let db = Connection::open(w.store.join("journal.sqlite3")).unwrap();
    assert_eq!(
        db.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        26
    );
    for column in [
        "outcome_kind",
        "outcome_reference",
        "outcome_phase",
        "notified_at",
    ] {
        let found: i64 = db
            .query_row(
                "SELECT count(*) FROM pragma_table_info('workspace_promises') WHERE name=?1",
                [column],
                |r| r.get::<_, i64>(0),
            )
            .unwrap();
        assert_eq!(found, 1, "{column}");
    }
    assert_eq!(w.show()["promises"], json!([]));
}

#[test]
fn schema22_upgrade_adds_linked_correction_queue() {
    let w = migrate_fixture("DROP TABLE workspace_linked_corrections; PRAGMA user_version=22;");
    let db = Connection::open(w.store.join("journal.sqlite3")).unwrap();
    assert_eq!(
        db.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        28
    );
    assert_eq!(
        db.query_row(
            "SELECT COUNT(*) FROM workspace_linked_corrections",
            [],
            |r| r.get::<_, i64>(0)
        )
        .unwrap(),
        0
    );
}

#[test]
fn schema23_upgrade_adds_terminal_interpretations() {
    let w = migrate_fixture("DROP TABLE workspace_terminal_partitions; PRAGMA user_version=23;");
    let db = Connection::open(w.store.join("journal.sqlite3")).unwrap();
    assert_eq!(
        db.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        28
    );
    assert_eq!(
        db.query_row(
            "SELECT COUNT(*) FROM workspace_terminal_partitions",
            [],
            |r| r.get::<_, i64>(0)
        )
        .unwrap(),
        0
    );
}

#[test]
fn schema24_upgrade_adds_tool_receipts() {
    let w = migrate_fixture(
        "DROP TABLE workspace_tool_claims; DROP TABLE workspace_tool_receipts; PRAGMA user_version=24;",
    );
    let db = Connection::open(w.store.join("journal.sqlite3")).unwrap();
    assert_eq!(
        db.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        28
    );
    assert_eq!(
        db.query_row("SELECT COUNT(*) FROM workspace_tool_receipts", [], |r| r
            .get::<_, i64>(0))
            .unwrap(),
        0
    );
}

#[test]
fn schema25_upgrade_adds_followup_storage_and_preserves_receipts() {
    let mut w = Workspace::empty();
    w.start();
    let db = prepare_downgrade(&mut w);
    db.execute_batch("PRAGMA user_version=25;").unwrap();
    db.execute("INSERT INTO workspace_tool_receipts VALUES ('token','actor','session','tool','transcript','digest',42,1)", []).unwrap();
    let before = rows(&db, "workspace_tool_receipts");
    drop(db);
    let db = open_upgraded(&mut w);
    assert_eq!(rows(&db, "workspace_tool_receipts"), before);
    for table in [
        "workspace_terminal_followups",
        "workspace_terminal_followup_receivers",
        "workspace_terminal_followup_heads",
        "workspace_terminal_followup_overflow",
        "workspace_terminal_followup_overflow_ack",
        "workspace_terminal_followup_compacted",
        "workspace_terminal_followup_compacted_ack",
    ] {
        assert_eq!(
            db.query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name=?1",
                [table],
                |r| r.get::<_, i64>(0)
            )
            .unwrap(),
            1,
            "{table}"
        );
        assert_eq!(
            db.query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r
                .get::<_, i64>(0))
                .unwrap(),
            0,
            "{table}"
        );
    }
}

#[test]
fn schema26_upgrade_rechecks_later_sources_and_preserves_initial_sources() {
    let (mut w, db) = stopped_fixture();
    db.execute_batch(DROP_RETIREMENT).unwrap();
    db.execute_batch("DROP TABLE workspace_terminal_followup_compacted_ack; DROP TABLE workspace_terminal_followup_compacted; PRAGMA user_version=26;").unwrap();
    for (id, prior, later) in [("initial", "one", "one"), ("later", "one", "two")] {
        db.execute("INSERT INTO workspace_terminal_followups(id,task,invocation_token,source_actor,provider_session,prior_tool,later_tool,transcript,command_digest,state,head_digest,source_digest,source,reason) VALUES (?1,?1,?1,'actor','session',?2,?3,'transcript','command','ready','head','digest','source','reason')", [id, prior, later]).unwrap();
        db.execute(
            "INSERT INTO workspace_terminal_followup_heads VALUES (?1,'session',?2)",
            [id, later],
        )
        .unwrap();
    }
    drop(db);
    let db = open_upgraded(&mut w);
    let observed = |id| {
        db.query_row("SELECT state,head_digest,source_digest,source,reason FROM workspace_terminal_followups WHERE id=?1", [id], |r| Ok((r.get::<_, String>(0)?,r.get::<_, Option<String>>(1)?,r.get::<_, Option<String>>(2)?,r.get::<_, Option<String>>(3)?,r.get::<_, Option<String>>(4)?))).unwrap()
    };
    assert_eq!(
        observed("later"),
        ("pending".into(), None, None, None, None)
    );
    assert_eq!(
        observed("initial"),
        (
            "ready".into(),
            Some("head".into()),
            Some("digest".into()),
            Some("source".into()),
            Some("reason".into())
        )
    );
    assert_eq!(
        db.query_row(
            "SELECT COUNT(*) FROM workspace_terminal_followup_heads WHERE task='later'",
            [],
            |r| r.get::<_, i64>(0)
        )
        .unwrap(),
        0
    );
    assert_eq!(
        db.query_row(
            "SELECT COUNT(*) FROM workspace_terminal_followup_heads WHERE task='initial'",
            [],
            |r| r.get::<_, i64>(0)
        )
        .unwrap(),
        1
    );
    for table in [
        "workspace_terminal_followup_compacted",
        "workspace_terminal_followup_compacted_ack",
    ] {
        assert_eq!(
            db.query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r
                .get::<_, i64>(0))
                .unwrap(),
            0
        );
    }
}

#[test]
fn schema27_upgrade_preserves_receipts_and_retirement_history() {
    let (mut w, db) = stopped_fixture();
    db.execute_batch("DROP TABLE workspace_retired_tool_sessions; PRAGMA user_version=27;")
        .unwrap();
    db.execute("INSERT INTO workspace_tool_receipts VALUES ('token','actor','session','tool','transcript','digest',42,1)", []).unwrap();
    db.execute("INSERT INTO workspace_tool_claims VALUES ('task','token','actor','session','tool','transcript','digest','request','ready','head',NULL)", []).unwrap();
    db.execute(
        "INSERT INTO workspace_tool_closed VALUES ('actor','session','tool')",
        [],
    )
    .unwrap();
    let tables = [
        "workspace_tool_receipts",
        "workspace_tool_claims",
        "workspace_tool_closed",
    ];
    let before: Vec<_> = tables.iter().map(|table| rows(&db, table)).collect();
    drop(db);
    let db = open_upgraded(&mut w);
    for (table, expected) in tables.iter().zip(before) {
        assert_eq!(rows(&db, table), expected, "{table}");
    }
    assert_eq!(
        db.query_row(
            "SELECT COUNT(*) FROM workspace_retired_tool_sessions",
            [],
            |r| r.get::<_, i64>(0)
        )
        .unwrap(),
        0
    );
    db.execute("INSERT INTO workspace_retired_tool_sessions VALUES ('session','actor','2026-12-11T00:00:00Z',1,1)", []).unwrap();
    let retired = rows(&db, "workspace_retired_tool_sessions");
    drop(db);
    w.stop();
    let db = open_upgraded(&mut w);
    assert_eq!(rows(&db, "workspace_retired_tool_sessions"), retired);
}
