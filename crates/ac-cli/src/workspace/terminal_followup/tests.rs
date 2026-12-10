use super::*;

fn fixture() -> Connection {
    let db = Connection::open_in_memory().unwrap();
    db.execute_batch("CREATE TABLE tasks(id TEXT,document TEXT); CREATE TABLE workspace_threads(id TEXT,target TEXT,session TEXT); CREATE TABLE workspace_tool_claims(task TEXT,provider_session TEXT,tool_id TEXT); CREATE TABLE workspace_tool_receipts(token TEXT,actor TEXT,provider_session TEXT,tool_id TEXT,transcript TEXT,command_digest TEXT); INSERT INTO tasks VALUES('t','{\"state\":{\"phase\":\"running\"}}'); INSERT INTO workspace_threads VALUES('thread','{\"kind\":\"task\",\"id\":\"t\"}','worker'); INSERT INTO workspace_tool_claims VALUES('t','p','tool-old'); INSERT INTO workspace_tool_receipts VALUES('new','main','p','tool-new','/tmp/fixture','digest');").unwrap();
    db.execute_batch(include_str!("../terminal_followup.sql"))
        .unwrap();
    db.execute_batch(include_str!("../terminal_followup_compact.sql"))
        .unwrap();
    db
}

#[test]
fn unknown_followup_fences_until_exact_recipient_ack_and_survives_route_change() {
    let db = fixture();
    let root = tempfile::tempdir().unwrap();
    enqueue(&db, "new").unwrap();
    assert!(!report_clear(&db, root.path(), "t", "worker").unwrap());
    let id: String = db
        .query_row("SELECT id FROM workspace_terminal_followups", [], |r| {
            r.get(0)
        })
        .unwrap();
    unknown(&db, &id, None, "Unproven ancestry").unwrap();
    let value = read(&db, root.path(), "t", &id, "worker").unwrap();
    assert!(read(&db, root.path(), "t", &id, "stranger").is_err());
    let digest = value["digest"].as_str().unwrap();
    assert!(acknowledge(&db, root.path(), "t", &id, "worker", None, "wrong").is_err());
    acknowledge(&db, root.path(), "t", &id, "worker", None, digest).unwrap();
    assert!(report_clear(&db, root.path(), "t", "worker").unwrap());
    db.execute("UPDATE workspace_threads SET session='new-worker'", [])
        .unwrap();
    enroll_thread(&db, "thread").unwrap();
    assert!(!report_clear(&db, root.path(), "t", "new-worker").unwrap());
    assert!(report_clear(&db, root.path(), "t", "worker").unwrap());
    db.execute(
        "UPDATE workspace_terminal_followups SET reason='tampered' WHERE id=?1",
        [id],
    )
    .unwrap();
    assert!(!report_clear(&db, root.path(), "t", "worker").unwrap());
}

#[test]
fn enqueue_does_not_advance_unverified_ancestry_and_cross_session_is_unknown() {
    let db = fixture();
    enqueue(&db, "new").unwrap();
    let count: i64 = db
        .query_row(
            "SELECT count(*) FROM workspace_terminal_followup_heads",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(count, 0);
    db.execute("INSERT INTO workspace_tool_receipts VALUES('cross','new-main','other','tool-x','/tmp/other','digest')",[]).unwrap();
    enqueue(&db, "cross").unwrap();
    let state: String = db
        .query_row(
            "SELECT state FROM workspace_terminal_followups WHERE invocation_token='cross'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(state, "unknown");
}

#[test]
fn restart_resolves_pending_initial_notice_as_unknown_without_silent_clear() {
    let root = tempfile::tempdir().unwrap();
    let mut db = storage::database(&root.path().join("journal.sqlite3")).unwrap();
    let tx = journal::store::begin(&mut db).unwrap();
    tx.execute("INSERT INTO workspace_tool_claims(task,invocation_token,actor,provider_session,tool_id,transcript,command_digest,request_digest,state) VALUES('task','token','main','provider','tool','/fixture','command','request','unknown')",[]).unwrap();
    let id = storage::digest(
        serde_json::to_string(&("task", "late-initial-source"))
            .unwrap()
            .as_bytes(),
    );
    tx.execute("INSERT INTO workspace_terminal_followups(id,task,invocation_token,source_actor,provider_session,prior_tool,later_tool,transcript,command_digest,state) VALUES(?1,'task','token','main','provider','tool','tool','/fixture','command','pending')",[&id]).unwrap();
    tx.commit().unwrap();
    drop(db);
    tick(root.path()).unwrap();
    let db = storage::read_database(&root.path().join("journal.sqlite3")).unwrap();
    let state: String = db
        .query_row(
            "SELECT state FROM workspace_terminal_followups WHERE id=?1",
            [&id],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(state, "unknown");
    assert!(verify_unknown(&db, &id).unwrap());
}

#[test]
fn restart_after_promotion_keeps_unavailable_initial_notice_as_unknown() {
    let root = tempfile::tempdir().unwrap();
    let mut db = storage::database(&root.path().join("journal.sqlite3")).unwrap();
    let tx = journal::store::begin(&mut db).unwrap();
    tx.execute("INSERT INTO workspace_tool_claims(task,invocation_token,actor,provider_session,tool_id,transcript,command_digest,request_digest,state,head_digest) VALUES('task','token','main','provider','tool','/fixture','command','request','ready','missing')",[]).unwrap();
    let id = storage::digest(
        serde_json::to_string(&("task", "late-initial-source"))
            .unwrap()
            .as_bytes(),
    );
    tx.execute("INSERT INTO workspace_terminal_followups(id,task,invocation_token,source_actor,provider_session,prior_tool,later_tool,transcript,command_digest,state) VALUES(?1,'task','token','main','provider','tool','tool','/fixture','command','pending')",[&id]).unwrap();
    tx.commit().unwrap();
    drop(db);
    tick(root.path()).unwrap();
    let db = storage::read_database(&root.path().join("journal.sqlite3")).unwrap();
    let state: String = db
        .query_row(
            "SELECT state FROM workspace_terminal_followups WHERE id=?1",
            [&id],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(state, "unknown");
    assert!(verify_unknown(&db, &id).unwrap());
}

#[test]
fn capacity_unknown_can_be_acknowledged_but_a_later_miss_refences() {
    let db = fixture();
    let root = tempfile::tempdir().unwrap();
    record_overflow(&db).unwrap();
    assert!(!report_clear(&db, root.path(), "t", "worker").unwrap());
    let value = read(&db, root.path(), "t", "overflow", "worker").unwrap();
    assert_eq!(value["state"], "unknown");
    let digest = value["digest"].as_str().unwrap();
    assert!(acknowledge(&db, root.path(), "t", "overflow", "stranger", None, digest).is_err());
    acknowledge(&db, root.path(), "t", "overflow", "worker", None, digest).unwrap();
    assert!(report_clear(&db, root.path(), "t", "worker").unwrap());
    record_overflow(&db).unwrap();
    assert!(!report_clear(&db, root.path(), "t", "worker").unwrap());
    assert!(acknowledge(&db, root.path(), "t", "overflow", "worker", None, digest).is_err());
}

#[test]
fn full_capacity_compacts_only_acknowledged_history_and_admits_next_candidate() {
    let db = fixture();
    db.execute_batch("WITH RECURSIVE n(i) AS (VALUES(1) UNION ALL SELECT i+1 FROM n WHERE i<4096) INSERT INTO workspace_terminal_followups(id,task,invocation_token,source_actor,provider_session,prior_tool,later_tool,transcript,command_digest,state,source_digest) SELECT 'f'||i,'t','token'||i,'main','p','old','later','/tmp/x','digest','unknown','ack' FROM n; INSERT INTO workspace_terminal_followup_receivers(followup,session,acknowledged_digest) SELECT id,'worker','ack' FROM workspace_terminal_followups; UPDATE workspace_terminal_followup_receivers SET acknowledged_digest=NULL WHERE followup='f1';").unwrap();
    enqueue(&db, "new").unwrap();
    let (count,retained,compacted): (i64,bool,i64) = db.query_row("SELECT (SELECT count(*) FROM workspace_terminal_followups), EXISTS(SELECT 1 FROM workspace_terminal_followups WHERE id='f1'),(SELECT count FROM workspace_terminal_followup_compacted WHERE task='t')",[],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?))).unwrap();
    assert_eq!(count, 4096);
    assert!(retained, "unacknowledged observations are never compacted");
    assert_eq!(compacted, 1);
    assert!(db.query_row("SELECT EXISTS(SELECT 1 FROM workspace_terminal_followups WHERE invocation_token='new')",[],|r|r.get::<_,bool>(0)).unwrap());
    let root = tempfile::tempdir().unwrap();
    let value = read(&db, root.path(), "t", "compacted", "worker").unwrap();
    assert_eq!(value["state"], "unknown");
    assert!(
        value["reason"]
            .as_str()
            .unwrap()
            .contains("individual history is unavailable")
    );
    let digest = value["digest"].as_str().unwrap();
    acknowledge(&db, root.path(), "t", "compacted", "worker", None, digest).unwrap();
    assert!(!compact::outstanding(&db, "t", "worker").unwrap());
}

#[test]
fn migration_purges_unscoped_later_text_and_revalidates_coverage() {
    let db = Connection::open_in_memory().unwrap();
    db.execute_batch(include_str!("../terminal_followup.sql"))
        .unwrap();
    db.execute("INSERT INTO workspace_terminal_followups(id,task,invocation_token,source_actor,provider_session,prior_tool,later_tool,transcript,command_digest,state,source_digest,source) VALUES('f','t','token','main','p','old','later','/tmp/x','command','ready','digest','sensitive secret')",[]).unwrap();
    db.execute(
        "INSERT INTO workspace_terminal_followup_heads VALUES('t','p','later')",
        [],
    )
    .unwrap();
    db.execute_batch(include_str!("../terminal_followup_compact.sql"))
        .unwrap();
    let (state,source,heads):(String,Option<String>,i64)=db.query_row("SELECT state,source,(SELECT count(*) FROM workspace_terminal_followup_heads) FROM workspace_terminal_followups WHERE id='f'",[],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?))).unwrap();
    assert_eq!(state, "pending");
    assert_eq!(source, None);
    assert_eq!(heads, 0);
}

#[test]
fn overflow_and_compacted_gaps_notify_until_explicit_exact_acknowledgment() {
    let db = fixture();
    let root = tempfile::tempdir().unwrap();
    record_overflow(&db).unwrap();
    assert!(recipients(&db).unwrap().contains(&"worker".to_string()));
    let notice = notice::first(&db, "worker").unwrap().unwrap();
    assert_eq!(notice.id, overflow::id("*"));
    assert!(!report_clear(&db, root.path(), "t", "worker").unwrap());
    acknowledge(
        &db,
        root.path(),
        "t",
        &notice.id,
        "worker",
        None,
        &notice.digest,
    )
    .unwrap();
    assert!(notice::first(&db, "worker").unwrap().is_none());
    db.execute(
        "INSERT INTO workspace_terminal_followup_compacted VALUES('t',1,'old')",
        [],
    )
    .unwrap();
    let notice = notice::first(&db, "worker").unwrap().unwrap();
    assert_eq!(notice.id, "compacted");
    assert!(!report_clear(&db, root.path(), "t", "worker").unwrap());
    assert!(acknowledge(&db, root.path(), "t", &notice.id, "worker", None, "stale").is_err());
    acknowledge(
        &db,
        root.path(),
        "t",
        &notice.id,
        "worker",
        None,
        &notice.digest,
    )
    .unwrap();
    assert!(report_clear(&db, root.path(), "t", "worker").unwrap());
    assert!(notice::first(&db, "worker").unwrap().is_none());
}

#[test]
fn independent_overflows_are_selected_and_acknowledged_by_stable_identity() {
    let db = fixture();
    let root = tempfile::tempdir().unwrap();
    db.execute(
        "INSERT INTO workspace_terminal_followup_overflow VALUES('*',1),('p',2)",
        [],
    )
    .unwrap();
    let first = notice::first(&db, "worker").unwrap().unwrap();
    assert_eq!(first.id, overflow::id("*"));
    let first_read = read(&db, root.path(), "t", &first.id, "worker").unwrap();
    assert_eq!(first_read["digest"], first.digest);
    acknowledge(
        &db,
        root.path(),
        "t",
        &first.id,
        "worker",
        None,
        &first.digest,
    )
    .unwrap();
    // A retry is idempotent and does not acknowledge the next provider.
    acknowledge(
        &db,
        root.path(),
        "t",
        &first.id,
        "worker",
        None,
        &first.digest,
    )
    .unwrap();
    assert!(!report_clear(&db, root.path(), "t", "worker").unwrap());
    let second = notice::first(&db, "worker").unwrap().unwrap();
    assert_eq!(second.id, overflow::id("p"));
    assert_ne!(first.digest, second.digest);
    assert_eq!(
        read(&db, root.path(), "t", "overflow", "worker").unwrap()["digest"],
        second.digest
    );
    assert!(
        acknowledge(
            &db,
            root.path(),
            "t",
            &second.id,
            "stranger",
            None,
            &second.digest
        )
        .is_err()
    );
    assert!(
        acknowledge(
            &db,
            root.path(),
            "t",
            &second.id,
            "worker",
            None,
            &first.digest
        )
        .is_err()
    );
    acknowledge(
        &db,
        root.path(),
        "t",
        &second.id,
        "worker",
        None,
        &second.digest,
    )
    .unwrap();
    assert!(report_clear(&db, root.path(), "t", "worker").unwrap());
    assert!(notice::first(&db, "worker").unwrap().is_none());
    db.execute("UPDATE workspace_terminal_followup_overflow SET generation=generation+1 WHERE provider_session='p'",[]).unwrap();
    assert!(
        acknowledge(
            &db,
            root.path(),
            "t",
            &second.id,
            "worker",
            None,
            &second.digest
        )
        .is_err()
    );
    assert!(!report_clear(&db, root.path(), "t", "worker").unwrap());
}
