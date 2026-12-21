use super::undo::undo_failed_problem;
use super::{Attempt, Delivery, Refusal, UNREAD, Unread, WATCHED, pending, unseen};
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
fn a_handoff_committed_between_scans_is_selected_in_the_next_scan() {
    let db = Connection::open_in_memory().unwrap();
    db.execute_batch(
        "CREATE TABLE workspace_sessions(id TEXT PRIMARY KEY, document TEXT) STRICT;
        CREATE TABLE workspace_threads(id TEXT PRIMARY KEY, target_key TEXT, target TEXT NOT NULL, revision INTEGER NOT NULL, generation INTEGER NOT NULL, session TEXT, route_role TEXT) STRICT;
        CREATE TABLE workspace_commissions(id TEXT PRIMARY KEY, role TEXT, document TEXT, generation INTEGER NOT NULL DEFAULT 0, session TEXT, revoked_at TEXT, revocation_reason TEXT) STRICT;
        CREATE TABLE workspace_comments(sequence INTEGER PRIMARY KEY, id TEXT NOT NULL UNIQUE, thread TEXT NOT NULL, actor TEXT NOT NULL, body TEXT NOT NULL, recorded_at TEXT NOT NULL, source TEXT NOT NULL, digest TEXT NOT NULL, report TEXT, report_commit TEXT) STRICT;
        CREATE TABLE workspace_promises(id TEXT PRIMARY KEY, resolution TEXT, outcome_kind TEXT) STRICT;
        CREATE TABLE workspace_acknowledgements(session TEXT NOT NULL, comment TEXT NOT NULL, recorded_at TEXT NOT NULL, amendment INTEGER NOT NULL DEFAULT 0, PRIMARY KEY(session, comment)) STRICT;
        CREATE TABLE workspace_amendments(sequence INTEGER PRIMARY KEY, comment TEXT NOT NULL, body TEXT NOT NULL, digest TEXT NOT NULL, recorded_at TEXT NOT NULL) STRICT;
        CREATE TABLE workspace_requests(sequence INTEGER PRIMARY KEY, key TEXT NOT NULL UNIQUE, request TEXT NOT NULL, receipt TEXT NOT NULL) STRICT;
        CREATE TABLE tasks(id TEXT PRIMARY KEY, document TEXT);
        CREATE TABLE workspace_occurrences(key TEXT UNIQUE, kind TEXT, source TEXT, ended_at TEXT);
        CREATE TABLE workspace_questions(sequence INTEGER PRIMARY KEY, id TEXT NOT NULL UNIQUE, thread TEXT NOT NULL, supersedes TEXT, document TEXT NOT NULL) STRICT;
        CREATE TABLE workspace_answers(id TEXT PRIMARY KEY, question TEXT NOT NULL) STRICT;
        CREATE TABLE workspace_issue_watches(question TEXT PRIMARY KEY, stopped_at TEXT) STRICT;
        CREATE TABLE workspace_returns(thread TEXT NOT NULL, session TEXT NOT NULL, through_sequence INTEGER NOT NULL) STRICT;
        CREATE TABLE workspace_deliveries(id TEXT PRIMARY KEY,session TEXT,thread TEXT,generation INTEGER,document TEXT,problem TEXT,seen_at TEXT);
        CREATE INDEX workspace_delivery_route ON workspace_deliveries(session, thread, generation);
        CREATE TABLE workspace_holds(thread TEXT PRIMARY KEY, seconds INTEGER NOT NULL) STRICT;
        CREATE TABLE workspace_wiki_heads(thread TEXT PRIMARY KEY, publication TEXT) STRICT;",
    )
    .unwrap();
    db.execute_batch(r#"
        INSERT INTO workspace_sessions VALUES ('worker-a', '{"engine":"codex","provider_session":"p"}'), ('worker-b', '{"engine":"codex"}'), ('worker-c', '{"engine":"codex"}');
        INSERT INTO workspace_commissions VALUES ('m1', 'main', '{}', 0, 'worker-a', NULL, NULL);
        INSERT INTO workspace_threads VALUES ('t1', 'main', '{"kind":"main"}', 1, 1, 'worker-a', NULL);
        INSERT INTO workspace_requests(key, request, receipt) VALUES ('bind-m1', '{"command":{"operation":"bind","commission":"m1","session":"worker-a"}}', '{}');
    "#).unwrap();
    assert!(
        pending(&db, None).unwrap().is_empty(),
        "nothing is pending before the later bind"
    );
    // A bind committed on the same connection is followed by a message: it is
    // main-authored at write time only if the next scan rebuilds the history
    // from the current request log.
    db.execute_batch(r#"
        INSERT INTO workspace_commissions VALUES ('m2', 'main', '{}', 0, 'worker-b', NULL, NULL);
        INSERT INTO workspace_requests(key, request, receipt) VALUES ('bind-m2', '{"command":{"operation":"bind","commission":"m2","session":"worker-b"}}', '{}');
        INSERT INTO workspace_comments(id, thread, actor, body, recorded_at, source, digest) VALUES ('c2', 't1', 'worker-b', 'later', '2026-01-03T00:00:00Z', '{}', 'x');
        INSERT INTO workspace_requests(key, request, receipt) VALUES ('c2', '{"command":{"operation":"comment","thread":"t1","body":"later"}}', '{}');
    "#).unwrap();
    let pending = pending(&db, None).unwrap();
    assert_eq!(
        pending.len(),
        1,
        "the post-bind message is selected in the next scan"
    );
    assert_eq!(pending[0].count, 1);
    assert_eq!(pending[0].thread, "t1");
    assert_eq!(pending[0].session, "worker-a");

    let mut observation: super::Observation = serde_json::from_value(json!({
        "session":"worker-a", "receiver":"ready", "detail":"refused", "observed_at":"now",
        "refused":[{"id":"c2","digest":"x"}]
    }))
    .unwrap();
    assert_eq!(
        super::refusing_now(&db, &observation).unwrap(),
        Refusal::Other
    );
    observation.refusal = Some(Refusal::Unreachable);
    assert_eq!(
        super::refusing_now(&db, &observation).unwrap(),
        Refusal::Unreachable,
        "the stored cause is the current refusal's cause"
    );
    db.execute("INSERT INTO workspace_amendments(comment,body,digest,recorded_at) VALUES ('c2','corrected','new-digest','now')", []).unwrap();
    assert_eq!(
        super::refusing_now(&db, &observation).unwrap(),
        Refusal::Absent,
        "old refusal must not block the corrected pending text"
    );
    observation.refused[0].digest = "new-digest".into();
    assert_eq!(
        super::refusing_now(&db, &observation).unwrap(),
        Refusal::Unreachable
    );
    db.execute("INSERT INTO workspace_acknowledgements VALUES ('worker-a','c2','now',(SELECT sequence FROM workspace_amendments WHERE comment='c2'))", []).unwrap();
    assert_eq!(
        super::refusing_now(&db, &observation).unwrap(),
        Refusal::Absent,
        "read text must not remain blocked"
    );
    db.execute(
        "DELETE FROM workspace_acknowledgements WHERE comment='c2'",
        [],
    )
    .unwrap();
    db.execute("DELETE FROM workspace_amendments WHERE comment='c2'", [])
        .unwrap();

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
                Some("r" | "a" | "p" | "t" | "judge" | "workspace_requests")
            )),
        "{plan:?}"
    );
    // The report and assessment requests both use unique keys around one task's verdicts.
    let judged: Vec<_> = plan
        .windows(4)
        .filter(|w| w[2].starts_with("SCAN j "))
        .collect();
    assert!(
        judged.len() == 1
            && judged[0][0]
                .starts_with("SEARCH r USING INDEX sqlite_autoindex_workspace_requests_1 (key=?)")
            && judged[0][1].starts_with("SEARCH t USING INDEX sqlite_autoindex_tasks_1 (id=?)")
            && judged[0][3].starts_with(
                "SEARCH judge USING INDEX sqlite_autoindex_workspace_requests_1 (key=?)"
            ),
        "{plan:?}"
    );

    // A successor gets only the new message. The same attempt must not be
    // searched again for each message, even by a second statement from Rust.
    let read = std::cell::Cell::new(false);
    db.create_scalar_function("read_once", 1, Default::default(), move |_| {
        if read.replace(true) {
            return Err(rusqlite::Error::UserFunctionError(
                "attempt read twice".into(),
            ));
        }
        Ok(true)
    })
    .unwrap();
    db.execute_batch(r#"
        UPDATE workspace_commissions SET revoked_at='now' WHERE id='m1';
        UPDATE workspace_threads SET session='worker-b', generation=2, route_role='main';
        INSERT INTO workspace_comments(id,thread,actor,body,recorded_at,source,digest)
            VALUES ('held','t1','commander','old','then','{}','x'),
                   ('also-held','t1','commander','next','then','{}','z'), ('new','t1','commander','new','now','{}','y');
        INSERT INTO workspace_acknowledgements VALUES ('worker-a','held','then',0), ('worker-a','also-held','then',0);
        INSERT INTO workspace_deliveries VALUES ('d','worker-a','t1',1,
            '{"id":"d","session":"worker-a","provider_session":"p","thread":"t1","generation":1,
             "messages":[{"id":"held","digest":"x"},{"id":"also-held","digest":"z"}]}',NULL,NULL);
        CREATE TEMP VIEW workspace_deliveries AS SELECT * FROM main.workspace_deliveries WHERE read_once(id);
    "#).unwrap();
    let next = super::pending(&db, None).unwrap();
    assert_eq!(next.len(), 1);
    assert_eq!(next[0].session, "worker-b");
    assert_eq!(next[0].commander, ["new"]);
    // A revocation ends a tenure and never starts one for its actor.
    db.execute_batch(r#"INSERT INTO workspace_requests(key, request, receipt) VALUES ('revoke-m2', '{"actor":"commander","command":{"operation":"revoke_commission","commission":"m2"}}', '{}');"#).unwrap();
    super::main_history::ensure(&db).unwrap();
    let holders: String = db
        .query_row(
            "SELECT group_concat(session) FROM (SELECT session FROM main_binds ORDER BY sequence)",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(holders, "worker-a,worker-b");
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
