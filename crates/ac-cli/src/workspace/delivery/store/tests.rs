use super::undo::undo_failed_problem;
use super::{
    Attempt, Delivery, UNREAD, Unread, WATCHED, main_history::loaded as history_loaded, pending,
    rules, unseen,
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
        .query_row(
            "SELECT COUNT(*) FROM main_events WHERE operation='revoke_commission'",
            [],
            |r| r.get(0),
        )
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
    // An append to the request log (for example a handoff committed between
    // two claims of one tick) moves the log, and the next scan refills.
    db.execute(
        "INSERT INTO workspace_requests(key, request, receipt) VALUES ('bind-more', '{\"command\":{\"operation\":\"bind\",\"commission\":\"main-more\",\"session\":\"worker-f\"}}', '{}')",
        [],
    )
    .unwrap();
    let changes = db.total_changes();
    rules(&db).unwrap();
    assert!(
        db.total_changes() > changes,
        "a moved request log refills the history"
    );
    let binds: i64 = db
        .query_row("SELECT COUNT(*) FROM main_binds", [], |r| r.get(0))
        .unwrap();
    assert_eq!(binds, 3, "the refilled history names the new bind");
    let changes = db.total_changes();
    rules(&db).unwrap();
    assert_eq!(
        db.total_changes(),
        changes,
        "an unmoved log still reuses the filled history"
    );
}

#[test]
fn a_handoff_committed_between_scans_is_selected_in_the_next_scan() {
    let db = Connection::open_in_memory().unwrap();
    db.execute_batch(
        "CREATE TABLE workspace_sessions(id TEXT PRIMARY KEY, document TEXT) STRICT;
        CREATE TABLE workspace_threads(id TEXT PRIMARY KEY, target_key TEXT, target TEXT NOT NULL, revision INTEGER NOT NULL, generation INTEGER NOT NULL, session TEXT, route_role TEXT) STRICT;
        CREATE TABLE workspace_commissions(id TEXT PRIMARY KEY, role TEXT, document TEXT, generation INTEGER NOT NULL DEFAULT 0, session TEXT, revoked_at TEXT, revocation_reason TEXT) STRICT;
        CREATE TABLE workspace_comments(sequence INTEGER PRIMARY KEY, id TEXT NOT NULL UNIQUE, thread TEXT NOT NULL, actor TEXT NOT NULL, body TEXT NOT NULL, recorded_at TEXT NOT NULL, source TEXT NOT NULL, digest TEXT NOT NULL, report TEXT, report_commit TEXT) STRICT;
        CREATE TABLE workspace_acknowledgements(session TEXT NOT NULL, comment TEXT NOT NULL, recorded_at TEXT NOT NULL, amendment INTEGER NOT NULL DEFAULT 0, PRIMARY KEY(session, comment)) STRICT;
        CREATE TABLE workspace_amendments(sequence INTEGER PRIMARY KEY, comment TEXT NOT NULL, body TEXT NOT NULL, digest TEXT NOT NULL, recorded_at TEXT NOT NULL) STRICT;
        CREATE TABLE workspace_requests(sequence INTEGER PRIMARY KEY, key TEXT NOT NULL UNIQUE, request TEXT NOT NULL, receipt TEXT NOT NULL) STRICT;
        CREATE TABLE tasks(id TEXT PRIMARY KEY, document TEXT);
        CREATE TABLE workspace_occurrences(key TEXT UNIQUE, kind TEXT, source TEXT, ended_at TEXT);
        CREATE TABLE workspace_questions(sequence INTEGER PRIMARY KEY, id TEXT NOT NULL UNIQUE, thread TEXT NOT NULL, supersedes TEXT, document TEXT NOT NULL) STRICT;
        CREATE TABLE workspace_answers(id TEXT PRIMARY KEY, question TEXT NOT NULL) STRICT;
        CREATE TABLE workspace_returns(thread TEXT NOT NULL, session TEXT NOT NULL, through_sequence INTEGER NOT NULL) STRICT;
        CREATE TABLE workspace_deliveries(id TEXT PRIMARY KEY,session TEXT,thread TEXT,generation INTEGER,document TEXT,problem TEXT,seen_at TEXT);
        CREATE INDEX workspace_delivery_route ON workspace_deliveries(session, thread, generation);
        CREATE TABLE workspace_holds(thread TEXT PRIMARY KEY, seconds INTEGER NOT NULL) STRICT;
        CREATE TABLE workspace_wiki_heads(thread TEXT PRIMARY KEY, publication TEXT) STRICT;",
    )
    .unwrap();
    db.execute(
        "INSERT INTO workspace_sessions VALUES ('worker-a', '{\"engine\":\"codex\"}'), ('worker-b', '{\"engine\":\"codex\"}'), ('worker-c', '{\"engine\":\"codex\"}')",
        [],
    )
    .unwrap();
    db.execute(
        "INSERT INTO workspace_commissions VALUES ('m1', 'main', '{}', 0, 'worker-a', NULL, NULL)",
        [],
    )
    .unwrap();
    db.execute(
        "INSERT INTO workspace_threads VALUES ('t1', 'main', '{\"kind\":\"main\"}', 1, 1, 'worker-a', NULL)",
        [],
    )
    .unwrap();
    db.execute(
        "INSERT INTO workspace_requests(key, request, receipt) VALUES ('bind-m1', '{\"command\":{\"operation\":\"bind\",\"commission\":\"m1\",\"session\":\"worker-a\"}}', '{}')",
        [],
    )
    .unwrap();
    assert!(
        pending(&db, None).unwrap().is_empty(),
        "nothing is pending before the later bind"
    );
    // A bind committed on the same connection moves the request log, and the
    // next message is written after the bind: it is main-authored at write
    // time only if the next scan reads the moved log.
    db.execute(
        "INSERT INTO workspace_commissions VALUES ('m2', 'main', '{}', 0, 'worker-b', NULL, NULL)",
        [],
    )
    .unwrap();
    db.execute(
        "INSERT INTO workspace_requests(key, request, receipt) VALUES ('bind-m2', '{\"command\":{\"operation\":\"bind\",\"commission\":\"m2\",\"session\":\"worker-b\"}}', '{}')",
        [],
    )
    .unwrap();
    db.execute(
        "INSERT INTO workspace_comments(id, thread, actor, body, recorded_at, source, digest) VALUES ('c2', 't1', 'worker-b', 'later', '2026-01-03T00:00:00Z', '{}', 'x')",
        [],
    )
    .unwrap();
    db.execute(
        "INSERT INTO workspace_requests(key, request, receipt) VALUES ('c2', '{\"command\":{\"operation\":\"comment\",\"thread\":\"t1\",\"body\":\"later\"}}', '{}')",
        [],
    )
    .unwrap();
    let pending = pending(&db, None).unwrap();
    assert_eq!(
        pending.len(),
        1,
        "the post-bind message is selected in the next scan"
    );
    assert_eq!(pending[0].count, 1);
    assert_eq!(pending[0].thread, "t1");
    assert_eq!(pending[0].session, "worker-a");

    // The 3b8e549 regression walked workspace_requests once per comment and
    // answer. Both lookups in the actual plan must be keyed, even through views.
    let plan: Vec<String> = db
        .prepare(&format!("EXPLAIN QUERY PLAN SELECT COUNT(*) {UNREAD}"))
        .unwrap()
        .query_map(["t1", "worker-a"], |row| row.get(3))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap();
    assert!(
        plan.iter()
            .any(|line| line.starts_with("SEARCH r USING") && line.contains("workspace_requests")),
        "{plan:?}"
    );
    assert!(
        plan.iter()
            .any(|line| line.starts_with("SEARCH p USING PRIMARY KEY (comment=")),
        "{plan:?}"
    );
    assert!(
        !plan.iter().any(|line| line.starts_with("SCAN ")
            && matches!(
                line.split_whitespace().nth(1),
                Some("r" | "a" | "p" | "workspace_requests")
            )),
        "{plan:?}"
    );
    // The 17129801 regression searched delivery documents per message through a route index
    // that cannot narrow a dense conversation, a plan shape the checks above accept. Count the
    // compiled cursors instead: attempts are read by the one collection per scan, and the
    // selection reads only its keyed result.
    let roots: Vec<(i64, String)> = db
        .prepare("SELECT rootpage,type FROM sqlite_schema WHERE tbl_name='workspace_deliveries'")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap();
    let opened = |sql: &str, params: &[&str], kinds: &[&str]| {
        let mut explain = db.prepare(&format!("EXPLAIN {sql}")).unwrap();
        let ops = explain.query_map(rusqlite::params_from_iter(params), |r| {
            Ok((
                r.get::<_, String>(1)?,
                r.get::<_, i64>(3)?,
                r.get::<_, i64>(4)?,
            ))
        });
        ops.unwrap()
            .map(Result::unwrap)
            .filter(|(op, root, schema)| {
                matches!(op.as_str(), "OpenRead" | "ReopenIdx")
                    && *schema == 0
                    && roots
                        .iter()
                        .any(|(r, k)| r == root && kinds.contains(&k.as_str()))
            })
            .count()
    };
    let unread = format!("SELECT COUNT(*) {UNREAD}");
    assert_eq!(opened(&unread, &["t1", "worker-a"], &["table", "index"]), 0);
    assert_eq!(opened(super::prior::COLLECT, &[], &["table", "index"]), 1);
    // One cursor can still loop once per message, so attempts must be the first loop of their
    // branch and outside any correlated subquery.
    let collect: Vec<(i64, i64, String)> = db
        .prepare(&format!("EXPLAIN QUERY PLAN {}", super::prior::COLLECT))
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(3)?)))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap();
    let (id, parent, _) = collect
        .iter()
        .find(|row| row.2 == "SCAN d")
        .unwrap_or_else(|| panic!("{collect:?}"));
    let looped =
        |row: &&(i64, i64, String)| row.2.starts_with("SCAN ") || row.2.starts_with("SEARCH ");
    let first = collect.iter().filter(looped).find(|row| row.1 == *parent);
    let mut above = std::iter::successors(Some(*parent), |p| {
        collect.iter().find(|row| row.0 == *p).map(|row| row.1)
    });
    assert!(first.is_some_and(|row| row.0 == *id), "{collect:?}");
    assert!(
        !above.any(|p| collect
            .iter()
            .any(|row| row.0 == p && row.2.starts_with("CORRELATED"))),
        "{collect:?}"
    );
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
