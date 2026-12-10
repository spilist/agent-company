use super::*;

#[test]
fn invocation_supports_multiple_tasks_and_closure_prevents_stale_claims() {
    let db = Connection::open_in_memory().unwrap();
    db.execute_batch("CREATE TABLE workspace_commissions(role TEXT,revoked_at TEXT,session TEXT); CREATE TABLE workspace_sessions(id TEXT,document TEXT); INSERT INTO workspace_commissions VALUES('main',NULL,'main'); INSERT INTO workspace_sessions VALUES('main','{\"id\":\"main\",\"engine\":\"claude\",\"provider_session\":\"p\",\"label\":\"main\",\"registered_at\":\"now\"}');").unwrap();
    db.execute_batch(include_str!("tool_receipts.sql")).unwrap();
    db.execute_batch("CREATE TABLE tasks(id TEXT,document TEXT); CREATE TABLE workspace_threads(target TEXT,session TEXT);").unwrap();
    db.execute_batch(include_str!("terminal_followup.sql"))
        .unwrap();
    let command_digest = "a".repeat(64);
    let observation = Observation {
        session: "p".into(),
        tool: "tool-1".into(),
        transcript: "/tmp/log".into(),
        command_digest,
    };
    let token = register(&db, "main", &observation).unwrap()["token"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(register(&db, "main", &observation).unwrap()["token"], token);
    let changed = Observation {
        command_digest: "c".repeat(64),
        ..observation
    };
    assert!(register(&db, "main", &changed).is_err());
    let request = "b".repeat(64);
    assert!(!claim(&db, "someone", &token, &request, "task").unwrap());
    assert!(claim(&db, "main", &token, &request, "task-1").unwrap());
    assert!(claim(&db, "main", &token, &request, "task-2").unwrap());
    assert!(!claim(&db, "main", &token, &request, "task-2").unwrap());
    close(&db, "main", "p", "tool-1").unwrap();
    assert!(!claim(&db, "main", &token, &request, "task-3").unwrap());
    assert!(register(&db, "main", &changed).is_err());
}

#[test]
fn expired_receipt_without_post_hook_is_never_marked_closed() {
    let db = Connection::open_in_memory().unwrap();
    db.execute_batch("CREATE TABLE workspace_commissions(role TEXT,revoked_at TEXT,session TEXT); CREATE TABLE workspace_sessions(id TEXT,document TEXT); INSERT INTO workspace_commissions VALUES('main',NULL,'main'); INSERT INTO workspace_sessions VALUES('main','{\"id\":\"main\",\"engine\":\"claude\",\"provider_session\":\"p\",\"label\":\"main\",\"registered_at\":\"now\"}');").unwrap();
    db.execute_batch(include_str!("tool_receipts.sql")).unwrap();
    db.execute_batch("CREATE TABLE tasks(id TEXT,document TEXT); CREATE TABLE workspace_threads(target TEXT,session TEXT);").unwrap();
    db.execute_batch(include_str!("terminal_followup.sql"))
        .unwrap();
    let make = |tool: &str| Observation {
        session: "p".into(),
        tool: tool.into(),
        transcript: "/tmp/log".into(),
        command_digest: "a".repeat(64),
    };
    let first = make("tool-one");
    let token = register(&db, "main", &first).unwrap()["token"]
        .as_str()
        .unwrap()
        .to_owned();
    assert!(claim(&db, "main", &token, &"b".repeat(64), "task").unwrap());
    db.execute(
        "UPDATE workspace_tool_receipts SET expires_at=unixepoch('now')-1",
        [],
    )
    .unwrap();
    register(&db, "main", &make("tool-two")).unwrap();
    let closed: bool = db
        .query_row(
            "SELECT closed FROM workspace_tool_receipts WHERE token=?1",
            [&token],
            |r| r.get(0),
        )
        .unwrap();
    assert!(
        !closed,
        "expiration must not imitate a provider post-tool callback"
    );
    assert!(!claim(&db, "main", &token, &"b".repeat(64), "another").unwrap());
    assert!(register(&db, "main", &first).is_err());
    db.execute("UPDATE workspace_tool_claims SET state='unknown',reason='The paired tool completion was not observed' WHERE task='task'", []).unwrap();
    register(&db, "main", &make("tool-three")).unwrap();
    close(&db, "main", "p", "tool-one").unwrap();
    let revived: String = db
        .query_row(
            "SELECT state FROM workspace_tool_claims WHERE task='task'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(
        revived, "pending",
        "late closure revives the retained claim even after another registration"
    );
}
