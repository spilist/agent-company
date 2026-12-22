#[path = "newer_build.rs"]
mod newer_build;

use super::Workspace;
use rusqlite::{Connection, params_from_iter, types::Value as SqlValue};
use serde_json::{Value, json};
use std::{fs, path::Path};

pub(super) fn upgrade_from_15(w: &mut Workspace) {
    w.stop();
    let db = Connection::open(w.store.join("journal.sqlite3")).unwrap();
    db.execute_batch(
        "DROP TABLE workspace_schedule_runs; DROP TABLE workspace_schedules; DROP TABLE workspace_nudges; DROP TABLE workspace_returns; DROP TABLE workspace_promises; DROP TABLE workspace_wiki_dismissals; DROP INDEX workspace_comment_reports; ALTER TABLE workspace_comments DROP COLUMN report_commit; ALTER TABLE workspace_comments DROP COLUMN report; PRAGMA user_version=15;",
    )
    .unwrap();
    drop(db);
    w.start();
}

fn migrate_fixture(downgrade: &str) -> Workspace {
    let mut w = Workspace::empty();
    w.start();
    w.stop();
    let db = Connection::open(w.store.join("journal.sqlite3")).unwrap();
    db.execute_batch(downgrade).unwrap();
    drop(db);
    w.start();
    w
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
        29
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
        w.start();
        let db = Connection::open(w.store.join("journal.sqlite3")).unwrap();
        assert_eq!(
            db.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))
                .unwrap(),
            29
        );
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
        29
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
        29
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
        29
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
        29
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
        29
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
        29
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
fn prerequisites_that_a_newer_build_stored_with_a_wait_are_read_and_kept() {
    let w = Workspace::new();
    w.open();
    let take = json!({"operation":"take","task":"ws-request-task","expected":w.basis()});
    let sortie = w.apply("take", "worker-a", take)["result"]["key"].clone();
    let wait = json!({"operation":"wait","task":"ws-request-task","expected":w.basis(),"sortie":sortie,"reason":"It needs the other task","resume_when":"The other task is accepted","uncertain":false});
    w.apply("wait", "worker-a", wait.clone());
    let named = json!([{"task":"ws-other-task","revision":2}]);
    let journal = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    let edited = journal
        .execute(
            "UPDATE journal SET request=json_set(request,'$.command.after',json('[\"ws-other-task\"]')) WHERE json_extract(request,'$.command.operation')='wait'",
            [],
        )
        .unwrap();
    assert_eq!(edited, 1);
    let edited = journal
        .execute(
            "UPDATE tasks SET document=json_set(document,'$.reports[0].after',json(?1)) WHERE id='ws-request-task'",
            [named.to_string()],
        )
        .unwrap();
    assert_eq!(edited, 1);
    let stored = || {
        let view = w.show();
        let entries = view["journal"]["entries"].as_array().unwrap();
        let wait = entries
            .iter()
            .find(|entry| entry["request"]["command"]["operation"] == "wait")
            .unwrap();
        let report = &view["journal"]["tasks"][0]["reports"][0];
        json!([wait["request"]["command"]["after"], report["after"]])
    };
    assert_eq!(stored(), json!([["ws-other-task"], named]));
    let revise = json!({"operation":"revise","task":"ws-request-task","expected":w.basis(),"title":"Changed","requirements":"1. Check it","consumer":"commander","reason":"Changed"});
    w.apply("revise", "commander", revise);
    assert_eq!(w.show()["journal"]["tasks"][0]["state"]["phase"], "ready");
    assert_eq!(stored(), json!([["ws-other-task"], named]));

    let take = json!({"operation":"take","task":"ws-request-task","expected":w.basis()});
    let sortie = w.apply("take-again", "worker-a", take)["result"]["key"].clone();
    let mut wait = wait;
    wait["expected"] = w.basis();
    wait["sortie"] = sortie;
    wait["after"] = json!(["ws-other-task"]);
    w.reject("wait-after", "worker-a", wait);
}
