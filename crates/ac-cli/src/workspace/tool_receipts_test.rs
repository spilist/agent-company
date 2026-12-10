use super::*;

fn fixture() -> Connection {
    let db = Connection::open_in_memory().unwrap();
    db.execute_batch("CREATE TABLE workspace_commissions(role TEXT,revoked_at TEXT,session TEXT); CREATE TABLE workspace_sessions(id TEXT,document TEXT); INSERT INTO workspace_commissions VALUES('main',NULL,'main'); INSERT INTO workspace_sessions VALUES('main','{\"id\":\"main\",\"engine\":\"claude\",\"provider_session\":\"p\",\"label\":\"main\",\"registered_at\":\"now\"}');").unwrap();
    db.execute_batch(include_str!("tool_receipts.sql")).unwrap();
    db.execute_batch("CREATE TABLE tasks(id TEXT,document TEXT); CREATE TABLE workspace_threads(target TEXT,session TEXT);").unwrap();
    for task in ["task", "task-1", "task-2", "task-3", "another"] {
        db.execute(
            "INSERT INTO tasks VALUES(?1,'{\"state\":{\"phase\":\"ready\"}}')",
            [task],
        )
        .unwrap();
    }
    db.execute_batch(include_str!("terminal_followup.sql"))
        .unwrap();
    db.execute_batch(include_str!("terminal_followup_compact.sql"))
        .unwrap();
    db.execute_batch(include_str!("tool_retirement.sql"))
        .unwrap();
    db
}

fn register_tool(db: &Connection, tool: &str) -> (Observation, String) {
    let observation = Observation {
        session: "p".into(),
        tool: tool.into(),
        transcript: "/tmp/log".into(),
        command_digest: "a".repeat(64),
    };
    let token = register(db, "main", &observation).unwrap()["token"]
        .as_str()
        .unwrap()
        .to_owned();
    (observation, token)
}

#[test]
fn invocation_supports_multiple_tasks_and_closure_prevents_stale_claims() {
    let db = fixture();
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
    let db = fixture();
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

#[test]
fn historical_pinned_claims_do_not_exhaust_active_capacity() {
    let db = fixture();
    db.execute_batch("WITH RECURSIVE n(i) AS (VALUES(1) UNION ALL SELECT i+1 FROM n WHERE i<4096) INSERT INTO tasks SELECT 'old-'||i,'{\"state\":{\"phase\":\"accepted\"}}' FROM n; WITH RECURSIVE n(i) AS (VALUES(1) UNION ALL SELECT i+1 FROM n WHERE i<4096) INSERT INTO workspace_tool_claims(task,invocation_token,actor,provider_session,tool_id,transcript,command_digest,request_digest,state,head_digest) SELECT 'old-'||i,'old-token','main','p','old-tool','/tmp/log','digest','digest','ready','pinned-head' FROM n;").unwrap();
    let (_, token) = register_tool(&db, "new-tool");
    assert!(claim(&db, "main", &token, &"b".repeat(64), "task-1").unwrap());
    assert_eq!(
        db.query_row(
            "SELECT count(*) FROM workspace_tool_claims WHERE head_digest='pinned-head'",
            [],
            |r| r.get::<_, i64>(0)
        )
        .unwrap(),
        4096
    );
    db.execute(
        "UPDATE tasks SET document='{\"state\":{\"phase\":\"ready\"}}' WHERE id LIKE 'old-%'",
        [],
    )
    .unwrap();
    assert!(!claim(&db, "main", &token, &"b".repeat(64), "task-2").unwrap());
    db.execute("UPDATE tasks SET document='{\"state\":{\"phase\":\"cancelled\"}}' WHERE id IN ('old-1','old-2')",[]).unwrap();
    assert!(claim(&db, "main", &token, &"b".repeat(64), "task-2").unwrap());
    assert_eq!(
        db.query_row(
            "SELECT count(*) FROM workspace_tool_claims WHERE head_digest='pinned-head'",
            [],
            |r| r.get::<_, i64>(0)
        )
        .unwrap(),
        4096
    );
}

#[test]
fn retirement_reclaims_tombstones_only_after_session_is_fenced_and_quiet() {
    let db = fixture();
    db.execute("INSERT INTO workspace_sessions VALUES('next','{\"id\":\"next\",\"engine\":\"claude\",\"provider_session\":\"next-provider\",\"label\":\"next\",\"registered_at\":\"now\"}')",[]).unwrap();
    let (old, token) = register_tool(&db, "tool-old");
    assert!(claim(&db, "main", &token, &"b".repeat(64), "task-1").unwrap());
    assert!(retire(&db, "worker", "p", false).is_err());
    assert!(
        retire(&db, "commander", "p", false).is_err(),
        "current provider is never retired"
    );
    db.execute("UPDATE workspace_commissions SET session='next'", [])
        .unwrap();
    assert!(
        retire(&db, "commander", "p", false).is_err(),
        "live receipt cannot be discarded"
    );
    close(&db, "main", "p", "tool-old").unwrap();
    assert!(
        retire(&db, "commander", "p", false).is_err(),
        "pending claim cannot be discarded"
    );
    db.execute(
        "UPDATE workspace_tool_claims SET state='ready',head_digest='pinned' WHERE task='task-1'",
        [],
    )
    .unwrap();
    db.execute(
        "INSERT INTO workspace_tool_closed VALUES('main','p','tool-old')",
        [],
    )
    .unwrap();
    db.execute("INSERT INTO workspace_terminal_followups(id,task,invocation_token,source_actor,provider_session,prior_tool,later_tool,transcript,command_digest,state) VALUES('pending','task-1',?1,'main','p','tool-old','tool-later','/tmp/log','digest','pending')",[&token]).unwrap();
    assert!(
        retire(&db, "commander", "p", false).is_err(),
        "pending follow-up cannot be discarded"
    );
    db.execute(
        "UPDATE workspace_terminal_followups SET state='unknown' WHERE id='pending'",
        [],
    )
    .unwrap();
    let receipt = retire(&db, "commander", "p", false).unwrap();
    assert_eq!(receipt["compacted_tombstones"], 1);
    assert_eq!(receipt["abandoned_unconfirmed"], false);
    assert_eq!(
        retire(&db, "commander", "p", false).unwrap(),
        receipt,
        "retry returns the original retirement receipt"
    );
    assert_eq!(
        db.query_row(
            "SELECT head_digest FROM workspace_tool_claims WHERE task='task-1'",
            [],
            |r| r.get::<_, String>(0)
        )
        .unwrap(),
        "pinned"
    );
    db.execute("UPDATE workspace_commissions SET session='main'", [])
        .unwrap();
    assert!(
        register(&db, "main", &old).is_err(),
        "rebinding an old provider cannot mint a receipt"
    );
    assert!(!claim(&db, "main", &token, &"b".repeat(64), "task-2").unwrap());
}

#[test]
fn retirement_requires_explicit_abandonment_of_unconfirmed_claims() {
    let db = fixture();
    db.execute("INSERT INTO workspace_sessions VALUES('next','{\"id\":\"next\",\"engine\":\"claude\",\"provider_session\":\"next-provider\",\"label\":\"next\",\"registered_at\":\"now\"}')",[]).unwrap();
    let (_, token) = register_tool(&db, "tool-old");
    assert!(claim(&db, "main", &token, &"b".repeat(64), "task-1").unwrap());
    db.execute(
        "UPDATE workspace_tool_receipts SET expires_at=unixepoch('now')-1",
        [],
    )
    .unwrap();
    db.execute("UPDATE workspace_tool_claims SET state='unknown',reason='The paired tool completion was not observed' WHERE task='task-1'",[]).unwrap();
    db.execute("UPDATE workspace_commissions SET session='next'", [])
        .unwrap();
    assert!(retire(&db, "commander", "p", false).is_err());
    let receipt = retire(&db, "commander", "p", true).unwrap();
    assert_eq!(receipt["abandoned_unconfirmed"], true);
    assert!(db.query_row("SELECT abandoned_unconfirmed FROM workspace_retired_tool_sessions WHERE provider_session='p'",[],|r|r.get::<_,bool>(0)).unwrap());
    close(&db, "main", "p", "tool-old").unwrap();
    let (state, reason): (String, String) = db
        .query_row(
            "SELECT state,reason FROM workspace_tool_claims WHERE task='task-1'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!(state, "unknown");
    assert!(reason.contains("remains unknown"));
    assert_eq!(retire(&db, "commander", "p", false).unwrap(), receipt);
}
