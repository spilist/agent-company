#[test]
fn full_session_capacity_refuses_without_evicting_pinned_entries() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("source");
    fs::write(&path, b"{}\n").unwrap();
    let mut db = Connection::open_in_memory().unwrap();
    prepare(&mut db).unwrap();
    for i in 0..SESSION_LIMIT {
        db.execute(
            "INSERT INTO capture VALUES(?1,?2,'stamp','tool',0,0,x'00',x'',1,'head')",
            params![format!("session-{i}"), format!("/source-{i}")],
        )
        .unwrap();
    }
    assert!(start(&mut db, &path, "new-session", "tool").is_err());
    assert_eq!(
        db.query_row("SELECT count(*) FROM capture", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        SESSION_LIMIT
    );
}

#[test]
fn unmarked_input_prevents_fallback_to_older_human_but_tool_results_do_not() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("source");
    let mut unknown: Value =
        serde_json::from_str(&row("unknown", json!("old"), "user", json!("unmarked"))).unwrap();
    unknown.as_object_mut().unwrap().remove("promptSource");
    unknown.as_object_mut().unwrap().remove("origin");
    let result = row(
        "result",
        json!("unknown"),
        "user",
        json!([{"type":"tool_result","tool_use_id":"previous","content":"done"}]),
    );
    let tool = row(
        "tool-row",
        json!("result"),
        "assistant",
        json!([{"type":"tool_use","id":"tool","name":"Bash","input":{"command":"run"}}]),
    );
    fs::write(
        &path,
        format!(
            "{}{}\n{}{}",
            row("old", Value::Null, "user", json!("older human")),
            unknown,
            result,
            tool
        ),
    )
    .unwrap();
    let mut db = Connection::open_in_memory().unwrap();
    start(&mut db, &path, "session", "tool").unwrap();
    let head = finish(&mut db, &path);
    let prefix = sources(&db, "session", "tool", &head).unwrap();
    assert!(prefix.input_unknown);
    assert!(prefix.nearest_input_unknown);
    assert_eq!(
        prefix
            .events
            .iter()
            .map(|e| e.id.as_str())
            .collect::<Vec<_>>(),
        ["old"]
    );

    let known_path = dir.path().join("known");
    let result = row(
        "result",
        json!("old"),
        "user",
        json!([{"type":"tool_result","tool_use_id":"previous","content":"done"}]),
    );
    fs::write(
        &known_path,
        format!(
            "{}{}{}",
            row("old", Value::Null, "user", json!("human")),
            result,
            row(
                "tool-row",
                json!("result"),
                "assistant",
                json!([{"type":"tool_use","id":"tool","name":"Bash","input":{"command":"run"}}])
            )
        ),
    )
    .unwrap();
    let mut known_db = Connection::open_in_memory().unwrap();
    start(&mut known_db, &known_path, "session", "tool").unwrap();
    let known_head = finish(&mut known_db, &known_path);
    let known = sources(&known_db, "session", "tool", &known_head).unwrap();
    assert!(!known.input_unknown);
    assert!(!known.nearest_input_unknown);

    let mut later = fs::OpenOptions::new().append(true).open(&path).unwrap();
    later
        .write_all(row("new", json!("tool-row"), "user", json!("new human")).as_bytes())
        .unwrap();
    later
        .write_all(
            row(
                "new-tool",
                json!("new"),
                "assistant",
                json!([{"type":"tool_use","id":"next","name":"Bash","input":{"command":"next"}}]),
            )
            .as_bytes(),
        )
        .unwrap();
    drop(later);
    start(&mut db, &path, "session", "next").unwrap();
    let next = finish(&mut db, &path);
    let prefix = sources(&db, "session", "next", &next).unwrap();
    assert!(prefix.input_unknown);
    assert!(!prefix.nearest_input_unknown);
    assert_eq!(prefix.events.last().unwrap().id, "new");
}
