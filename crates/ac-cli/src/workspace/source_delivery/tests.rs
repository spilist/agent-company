use super::*;

fn state(db: &Connection) -> String {
    db.query_row(
        "SELECT state FROM workspace_tool_claims WHERE task='task'",
        [],
        |r| r.get(0),
    )
    .unwrap()
}

#[test]
fn source_access_is_limited_to_assignee_consumer_main_and_commander() {
    let db = Connection::open_in_memory().unwrap();
    db.execute_batch("CREATE TABLE tasks(id TEXT,document TEXT); CREATE TABLE workspace_threads(target TEXT,session TEXT); CREATE TABLE workspace_commissions(role TEXT,revoked_at TEXT,session TEXT); INSERT INTO tasks VALUES('task','{\"revisions\":[{\"consumer\":\"reader\"}]}'); INSERT INTO workspace_threads VALUES('{\"kind\":\"task\",\"id\":\"task\"}','worker'); INSERT INTO workspace_commissions VALUES('main',NULL,'main');").unwrap();
    for actor in ["commander", "worker", "reader", "main"] {
        assert!(authorized(&db, actor, "task").unwrap(), "{actor}");
    }
    assert!(!authorized(&db, "stranger", "task").unwrap());
}

#[test]
fn pending_capture_waits_for_tool_closure_and_expired_receipt_is_unknown() {
    let root = tempfile::tempdir().unwrap();
    let mut db = storage::database(&root.path().join("journal.sqlite3")).unwrap();
    let tx = journal::store::begin(&mut db).unwrap();
    tx.execute("INSERT INTO workspace_tool_receipts VALUES('token','main','session','tool','/missing','digest',unixepoch('now')+120,0)", []).unwrap();
    tx.execute("INSERT INTO workspace_tool_claims(task,invocation_token,actor,provider_session,tool_id,transcript,command_digest,request_digest,state) VALUES('task','token','main','session','tool','/missing','digest','request','pending')", []).unwrap();
    tx.commit().unwrap();
    drop(db);
    tick(root.path()).unwrap();
    let db = storage::database(&root.path().join("journal.sqlite3")).unwrap();
    assert_eq!(state(&db), "pending");
    assert!(!root.path().join(ARCHIVE).exists());
    db.execute(
        "UPDATE workspace_tool_receipts SET expires_at=unixepoch('now')-1",
        [],
    )
    .unwrap();
    drop(db);
    tick(root.path()).unwrap();
    let db = storage::read_database(&root.path().join("journal.sqlite3")).unwrap();
    assert_eq!(state(&db), "unknown");
    assert!(!root.path().join(ARCHIVE).exists());
    drop(db);
    let mut db = storage::database(&root.path().join("journal.sqlite3")).unwrap();
    let tx = journal::store::begin(&mut db).unwrap();
    super::super::tool_receipts::close(&tx, "main", "session", "tool").unwrap();
    tx.commit().unwrap();
    assert_eq!(
        state(&db),
        "pending",
        "late closure must revive the capture"
    );
}

#[test]
fn worker_timeout_persists_unknown_and_fences_report() {
    let root = tempfile::tempdir().unwrap();
    let mut db = storage::database(&root.path().join("journal.sqlite3")).unwrap();
    let tx = journal::store::begin(&mut db).unwrap();
    tx.execute("INSERT INTO workspace_sessions VALUES('worker','{}')", [])
        .unwrap();
    tx.execute("INSERT INTO missions VALUES('mission','{}')", [])
        .unwrap();
    tx.execute(
        "INSERT INTO tasks VALUES('task','mission','{\"revisions\":[{\"consumer\":\"reader\"}]}')",
        [],
    )
    .unwrap();
    tx.execute(
        "UPDATE workspace_threads SET session='worker' WHERE id='task'",
        [],
    )
    .unwrap();
    tx.execute("INSERT INTO workspace_tool_receipts VALUES('token','main','session','tool','/missing','digest',unixepoch('now')+120,0)", []).unwrap();
    tx.execute("INSERT INTO workspace_tool_claims(task,invocation_token,actor,provider_session,tool_id,transcript,command_digest,request_digest,state) VALUES('task','token','main','session','tool','/missing','digest','request','pending')", []).unwrap();
    tx.commit().unwrap();
    drop(db);
    assert!(timeout(root.path(), "stranger", "task").is_err());
    let result = timeout(root.path(), "worker", "task").unwrap();
    assert_eq!(result["state"], "pending");
    assert_eq!(result["followups"][0]["state"], "unknown");
    assert_eq!(result["followups"][0]["recipient"], "worker");
    let db = storage::read_database(&root.path().join("journal.sqlite3")).unwrap();
    assert!(
        !super::super::terminal_followup::report_clear(&db, root.path(), "task", "worker").unwrap()
    );
}

#[test]
fn headless_input_without_proven_human_origin_is_partial() {
    let root = tempfile::tempdir().unwrap();
    let mut db = storage::database(&root.path().join("journal.sqlite3")).unwrap();
    let tx = journal::store::begin(&mut db).unwrap();
    let engine = ac_agents::ids()
        .find(|id| ac_agents::agent(id).is_some_and(|a| a.tool_context()))
        .unwrap();
    let document = json!({"id":"main","engine":engine,"provider_session":"session","label":"main","registered_at":"now"});
    tx.execute(
        "INSERT INTO workspace_sessions(id,document) VALUES('main',?1)",
        [document.to_string()],
    )
    .unwrap();
    tx.commit().unwrap();
    drop(db);
    let row = json!({"uuid":"event","parentUuid":null,"sessionId":"session","timestamp":"2026-12-10T00:00:00Z","type":"user","isSidechain":false,"promptSource":"sdk","entrypoint":"sdk-cli","message":{"role":"user","content":"unproven source"}});
    let event = ac_agents::agent(engine)
        .unwrap()
        .decode(&row)
        .unwrap()
        .event
        .unwrap();
    let human_row = json!({"uuid":"earlier","parentUuid":null,"sessionId":"session","timestamp":"2026-12-09T00:00:00Z","type":"user","isSidechain":false,"promptSource":"typed","origin":{"kind":"human"},"message":{"role":"user","content":"earlier human"}});
    let human = ac_agents::agent(engine)
        .unwrap()
        .decode(&human_row)
        .unwrap()
        .event
        .unwrap();
    let (messages, unknown, nearest) =
        classify(root.path(), "main", "session", vec![human, event]).unwrap();
    assert_eq!(
        messages.len(),
        1,
        "full access retains the earlier human event"
    );
    assert!(unknown);
    assert!(
        nearest.is_none(),
        "worker access must not substitute an older event"
    );
    let queued_row = json!({"uuid":"queued","parentUuid":"earlier","sessionId":"session","timestamp":"2026-12-10T00:00:00Z","type":"attachment","isSidechain":false,"attachment":{"type":"queued_command","commandMode":"prompt","origin":{"kind":"human"},"prompt":[{"type":"text","text":"new queued input"},{"type":"image","source":{"type":"base64","media_type":"image/png","data":"AQ=="}}]}});
    let queued = ac_agents::agent(engine)
        .unwrap()
        .decode(&queued_row)
        .unwrap()
        .event
        .unwrap();
    let (messages, _, nearest) = classify(root.path(), "main", "session", vec![queued]).unwrap();
    assert_eq!(nearest.as_deref(), Some("queued"));
    assert_eq!(
        messages[0].content[1]["type"], "image",
        "attachments stay with the original input"
    );
}

#[test]
fn missing_shared_head_does_not_promote_another_task() {
    let root = tempfile::tempdir().unwrap();
    let mut db = storage::database(&root.path().join("journal.sqlite3")).unwrap();
    let tx = journal::store::begin(&mut db).unwrap();
    tx.execute("INSERT INTO workspace_tool_receipts VALUES('token','main','session','tool','/missing','digest',unixepoch('now')+120,1)", []).unwrap();
    for task in ["first", "second"] {
        tx.execute("INSERT INTO workspace_tool_claims(task,invocation_token,actor,provider_session,tool_id,transcript,command_digest,request_digest,state) VALUES(?1,'token','main','session','tool','/missing','digest','request','pending')", [task]).unwrap();
    }
    tx.execute("UPDATE workspace_tool_claims SET state='partial',head_digest='pinned',reason='earlier unknown' WHERE task='first'", []).unwrap();
    tx.commit().unwrap();
    drop(db);
    tick(root.path()).unwrap();
    let db = storage::read_database(&root.path().join("journal.sqlite3")).unwrap();
    let result: (String, Option<String>) = db
        .query_row(
            "SELECT state,head_digest FROM workspace_tool_claims WHERE task='second'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!(result, ("unknown".into(), None));
    assert!(!root.path().join(ARCHIVE).exists());
}
