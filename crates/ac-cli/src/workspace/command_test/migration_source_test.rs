#[test]
fn schema31_upgrade_rechecks_later_sources_and_preserves_initial_sources() {
    let mut w = Workspace::new();
    w.open();
    let source = w.show()["comments"][0]["source"].clone();
    w.stop();
    let db = Connection::open(w.store.join("journal.sqlite3")).unwrap();
    db.execute_batch(DROP_RETIREMENT).unwrap();
    db.execute_batch("DROP TABLE workspace_terminal_followup_compacted_ack; DROP TABLE workspace_terminal_followup_compacted; PRAGMA user_version=31;").unwrap();
    for (id, prior, later) in [("initial", "one", "one"), ("later", "one", "two")] {
        db.execute("INSERT INTO workspace_terminal_followups(id,task,invocation_token,source_actor,provider_session,prior_tool,later_tool,transcript,command_digest,state,head_digest,source_digest,source,reason) VALUES (?1,?1,?1,'actor','session',?2,?3,'transcript','command','ready','head','digest','source','reason')", [id, prior, later]).unwrap();
        db.execute(
            "INSERT INTO workspace_terminal_followup_heads VALUES (?1,'session',?2)",
            [id, later],
        )
        .unwrap();
    }
    drop(db);
    // Run the real transactional migration without starting the controller: its
    // follow-up worker may immediately resolve the newly pending record.
    let request = w.directory.path().join("migration-request.json");
    fs::write(&request, json!({"key":"migration-check","actor":"officer","command":{"operation":"mission","title":"Migration verification","intent":"Verify the old source is rechecked.","source":source}}).to_string()).unwrap();
    super::super::success(
        std::process::Command::new(env!("CARGO_BIN_EXE_ac"))
            .args(["journal", "apply"])
            .arg(&w.store)
            .arg(request)
            .output()
            .unwrap(),
    );
    let db = Connection::open(w.store.join("journal.sqlite3")).unwrap();
    assert_eq!(
        db.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        33
    );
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
