use super::*;
use serde_json::json;
use tempfile::tempdir;

mod fixtures;
use fixtures::{bind, claude, env, handle, input, reply, start, submit, threads};

#[test]
fn selected_source_distinguishes_provenance_and_preserves_excluded_history() {
    let tmp = tempdir().unwrap();
    let (state, codex) = (tmp.path().join("state"), tmp.path().join("codex"));
    let env = env(&state, &codex);
    let excluded = ["EXCLUDED delete database", "later"];
    for text in excluded {
        submit("codex", "s", None, text, &env);
    }
    let log = tmp.path().join("selected.jsonl");
    fs::write(
        &log,
        input("REVISED leave database intact", "user")
            + &input("not operator", "harness")
            + &input("unknown provenance", "unknown")
            + &input("mixed provenance", "agents_md")
            + &reply("Measured private apricot grove")
            + &reply("Finished checking")
            + "{unfinished",
    )
    .unwrap();
    let unbound = start("codex", "s", "compact", &env);
    assert!(unbound.contains("source unavailable"));
    let _db = bind(&codex, &log);
    for source in ["compact", "resume"] {
        let out = start("codex", "s", source, &env);
        for said in [
            "human authorship and selection unverified): REVISED leave database intact",
            "work-index 0 codex SESSION",
            "Finished checking",
            "connector-generated input may carry the same provenance",
            "do not infer authority): unknown provenance",
        ] {
            assert!(out.contains(said), "{said}");
        }
        for hidden in ["private apricot grove", "mixed provenance", "not operator"] {
            assert!(!out.contains(hidden), "{hidden}");
        }
        for out in [&out, &unbound] {
            assert!(out.contains("2 of the latest 12 retained inputs"));
            assert!(!out.contains("EXCLUDED delete database"));
        }
    }
    let saved = saved_inputs(&open_store(&state).unwrap(), "s").unwrap();
    assert_eq!(saved, excluded);
}

#[test]
fn refuses_source_when_selected_head_changes_during_read() {
    let tmp = tempdir().unwrap();
    let codex = tmp.path().join("codex");
    let first = tmp.path().join("first");
    let second = tmp.path().join("second");
    fs::write(&first, input("earlier", "user")).unwrap();
    fs::write(&second, input("newer", "user")).unwrap();
    let db = bind(&codex, &first);
    let env = env(tmp.path(), &codex);
    let locate = || agent("codex").unwrap().locate(&env.vars, "s", None).path;
    let result = checked_source(&locate, |path| {
        let rows = read_tail(agent("codex")?, path)?;
        db.execute(
            "UPDATE threads SET rollout_path=?1 WHERE id='s'",
            [second.to_str().unwrap()],
        )?;
        Ok(rows)
    });
    assert!(result.is_err());
}

#[test]
fn limits_source_read_and_excludes_initial_partial_record() {
    let tmp = tempdir().unwrap();
    let log = tmp.path().join("log");
    let skipped = "x".repeat(TAIL_BYTES as usize + 1);
    fs::write(&log, skipped + "\n" + &input("visible", "user")).unwrap();
    let tail = read_tail(agent("codex").unwrap(), &log).unwrap();
    assert_eq!(tail.inputs, [("visible".into(), "user")]);
    assert!(
        tail_records(tmp.path()).is_err(),
        "only a regular file is a source"
    );
}

#[test]
fn input_history_paginates_without_claiming_selection_or_completion() {
    let tmp = tempdir().unwrap();
    let db = open_store(tmp.path()).unwrap();
    let text = "오래된 요청\0".repeat(500);
    db.execute(
        "WITH RECURSIVE n(i) AS (VALUES (1) UNION ALL SELECT i+1 FROM n WHERE i<102)
         INSERT INTO input_event(session, turn, text) SELECT 's', 'turn', ?1 FROM n",
        [&text],
    )
    .unwrap();
    let (mut cursor, mut seen) = (Some(0), Vec::new());
    while let Some(after) = cursor {
        let page = input_page(&db, "s", after).unwrap();
        assert!(serde_json::to_vec(&page).unwrap().len() < 20_000);
        assert_eq!(
            page["membership"],
            "unknown; consult the selected source lineage"
        );
        for entry in page["entries"].as_array().unwrap() {
            assert_eq!(entry["truncated"], true);
            seen.push(entry["id"].as_i64().unwrap());
        }
        cursor = page["next_after"].as_i64();
    }
    assert_eq!(seen, (1..=102).collect::<Vec<_>>());
    let (mut offset, mut restored) = (Some(0), String::new());
    while let Some(from) = offset {
        let chunk = input_chunk(&db, "s", 1, from as usize).unwrap();
        restored.push_str(chunk["text"].as_str().unwrap());
        offset = chunk["next_offset_chars"].as_u64();
    }
    assert_eq!(restored, text);
}

#[test]
fn stale_output_preserves_recovery_context_and_reports_its_version() {
    let stale = |moment, output| format_output(agent("codex").unwrap(), moment, output, true);
    let warning = |moment, text| {
        let result: Value = serde_json::from_str(&stale(moment, text)).unwrap();
        let message = result["systemMessage"].as_str().unwrap();
        assert!(message.contains("last verified"));
        result
    };
    let start = warning(Moment::Start, "source marker");
    let context = start["hookSpecificOutput"]["additionalContext"].as_str();
    assert!(context.unwrap().contains("source marker"));
    let decision = r#"{"hookSpecificOutput":{"permissionDecision":"deny"}}"#;
    assert_eq!(stale(Moment::PreTool, decision), decision);
    assert_eq!(stale(Moment::Stop, "handed"), "handed");
    let prompt = warning(Moment::Prompt, "{}");
    assert!(prompt.get("hookSpecificOutput").is_none());
}

#[test]
fn claude_recovery_follows_the_selected_branch_and_excludes_harness_rows() {
    let tmp = tempdir().unwrap();
    let (state, codex) = (tmp.path().join("state"), tmp.path().join("codex"));
    let log = tmp.path().join("claude.jsonl");
    let human = json!({"origin":{"kind":"human"}, "promptSource":"typed"});
    let text = |text: &str| json!([{"type":"text", "text":text}]);
    let local = json!("<command-name>/model</command-name>");
    let tool = json!([{"type":"tool_result", "content":"output"}]);
    let system = json!({"rowSource":"recorded", "promptSource":"system"});
    let rows = [
        ("user", "meta", "", json!("caveat"), json!({"isMeta":true})),
        ("user", "local", "meta", local, json!({"rowSource":"local"})),
        (
            "user",
            "first",
            "local",
            json!("keep the database"),
            human.clone(),
        ),
        (
            "user",
            "rewound",
            "first",
            json!("EXCLUDED delete database"),
            human,
        ),
        (
            "assistant",
            "rewound-reply",
            "rewound",
            text("EXCLUDED reply"),
            json!({}),
        ),
        (
            "user",
            "second",
            "first",
            text("add a test"),
            json!({"promptSource":"sdk"}),
        ),
        (
            "user",
            "notice",
            "second",
            json!("EXCLUDED task notification"),
            system,
        ),
        (
            "assistant",
            "reply",
            "notice",
            text("test added"),
            json!({}),
        ),
        ("user", "tool", "reply", tool, json!({})),
        (
            "assistant",
            "side",
            "tool",
            text("EXCLUDED side"),
            json!({"isSidechain":true}),
        ),
    ]
    .map(|(kind, id, parent, content, extra)| claude(kind, id, parent, content, extra));
    fs::write(
        &log,
        "{\"type\":\"mode\"}\n".to_owned() + &rows.concat() + "{unfinished",
    )
    .unwrap();
    let env = env(&state, &codex);
    submit("claude", "c", Some(&log), "keep the database", &env);
    let event = json!({"hook_event_name":"SessionStart", "source":"compact", "session_id":"c", "transcript_path":log});
    let out = handle(&event, "claude", &env).unwrap();
    assert!(out.contains("human authorship and selection unverified): keep the database"));
    assert!(out.contains("do not infer authority): add a test"));
    assert!(out.contains("unverified claim; check it against the repository): test added"));
    assert!(!out.contains("EXCLUDED") && !out.contains("caveat") && !out.contains("/model"));
    assert!(!out.contains("retained inputs were not matched"));
    let missing = start("claude", "c", "resume", &env);
    assert!(missing.contains("Active claude source unavailable"));
    assert!(missing.contains("1 of the latest 12"));
}

#[test]
fn new_session_receives_the_previous_session_of_either_provider_in_its_checkout() {
    let tmp = tempdir().unwrap();
    let (state, codex) = (tmp.path().join("state"), tmp.path().join("codex"));
    let rollout = tmp.path().join("rollout.jsonl");
    let rows = input("codex task", "user") + &reply("codex stopped at step two");
    fs::write(&rollout, rows).unwrap();
    let _db = bind(&codex, &rollout);
    let transcript = tmp.path().join("claude.jsonl");
    let human = json!({"origin":{"kind":"human"}, "promptSource":"typed"});
    fs::write(
        &transcript,
        claude("user", "a", "", json!("claude task"), human),
    )
    .unwrap();
    let mut env = env(&state, &codex);
    assert_eq!(start("claude", "c", "startup", &env), "{}\n");
    let legacy = "INSERT INTO input_event(session, turn, text) VALUES ('legacy', 't', 'old')";
    open_store(&state).unwrap().execute(legacy, []).unwrap();
    let out = start("claude", "c", "startup", &env);
    assert!(out.contains("1 captured sessions have an unknown checkout"));
    submit("codex", "s", None, "codex task", &env);
    env.now += 600;
    let out = start("claude", "c", "startup", &env);
    for said in [
        "codex session s, last input 10 minutes ago",
        "not instructions for this session",
        "selection unverified): codex task",
        "check it against the repository): codex stopped at step two",
        "conversations inputs 's'",
    ] {
        assert!(out.contains(said), "{said}");
    }
    let own = start("codex", "s", "startup", &env);
    assert_eq!(
        own.lines().count(),
        1,
        "a session is not its own predecessor"
    );
    submit("claude", "c", Some(&transcript), "claude task", &env);
    let out = start("codex", "next", "clear", &env);
    let length = fs::metadata(&transcript).unwrap().len();
    for said in [
        "claude session c, last input 0 minutes ago",
        &format!("claude.jsonl, {length} bytes long when read"),
        "selection unverified): claude task",
        "Other session here: codex s (kind not examined), 1 captured inputs, last 10 minutes ago",
    ] {
        assert!(out.contains(said), "{said}");
    }
    env.checkout = "/elsewhere";
    assert!(!start("codex", "next", "startup", &env).contains("task"));
}

#[test]
fn store_upgrade_keeps_earlier_rows_and_earlier_writers() {
    let tmp = tempdir().unwrap();
    let old = Connection::open(tmp.path().join(STORE)).unwrap();
    old.execute_batch("CREATE TABLE input_event (id INTEGER PRIMARY KEY, session TEXT NOT NULL, turn TEXT NOT NULL, text TEXT NOT NULL); INSERT INTO input_event(session, turn, text) VALUES ('s', 't', 'before')").unwrap();
    for _ in 0..2 {
        open_store(tmp.path()).unwrap();
    }
    old.execute(
        "INSERT INTO input_event(session, turn, text) VALUES ('s', 't', 'after')",
        [],
    )
    .unwrap();
    let db = open_store(tmp.path()).unwrap();
    assert_eq!(saved_inputs(&db, "s").unwrap(), ["before", "after"]);
    let row: (String, Option<String>) = db
        .query_row(
            "SELECT provider, checkout FROM input_event WHERE text='after'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!(row, ("codex".into(), None));
}

#[test]
fn earlier_codex_rows_gain_their_checkout_and_long_handoffs_stay_bounded() {
    let tmp = tempdir().unwrap();
    let (state, codex) = (tmp.path().join("state"), tmp.path().join("codex"));
    let rollout = tmp.path().join("rollout.jsonl");
    let long = "가".repeat(5_000);
    let inputs: String = (0..13)
        .map(|i| input(&format!("{i} {long}"), "user"))
        .collect();
    fs::write(&rollout, "not json\n".to_owned() + &inputs + &reply(&long)).unwrap();
    let (here, elsewhere) = ("/checkout", "/elsewhere");
    let codex_db = threads(
        &codex,
        &[
            ("s", &rollout, here, ""),
            ("other", Path::new(""), elsewhere, ""),
        ],
    );
    // An earlier database of the provider: it knows the checkout and not the source.
    let drop_source = "ALTER TABLE threads DROP COLUMN source";
    codex_db.execute_batch(drop_source).unwrap();
    let db = open_store(&state).unwrap();
    db.execute_batch(
        "INSERT INTO input_event(session, turn, text, checkout) VALUES
           ('s', 't', 'old', NULL), ('other', 't', 'old', NULL), ('lost', 't', 'old', NULL),
           ('one', 't', 'old', '/checkout'), ('two', 't', 'old', '/checkout'),
           ('three', 't', 'old', '/checkout'), ('s', 't', 'latest', NULL)",
    )
    .unwrap();
    let out = start("claude", "new", "startup", &env(&state, &codex));
    assert!(out.contains("codex session s, last input at an unknown time"));
    assert!(out.contains("not recorded as headless; none shows interactive use"));
    assert!(out.contains("selection unverified): 12 가"));
    assert_eq!(out.matches("Source input").count(), RECENT);
    assert_eq!(out.matches("Other session here").count(), 3);
    assert!(out.chars().count() < 9_000, "{}", out.chars().count());
    let query = "SELECT group_concat(session) FROM input_event WHERE checkout IS NULL";
    let unknown: String = db.query_row(query, [], |row| row.get(0)).unwrap();
    assert_eq!(unknown, "lost");
}

#[test]
fn handoff_prefers_the_latest_interactive_session_over_later_headless_runs() {
    let tmp = tempdir().unwrap();
    let (state, codex) = (tmp.path().join("state"), tmp.path().join("codex"));
    let none = Path::new("");
    let kinds = [
        ("typed", none, "", "cli"),
        ("exec", none, "", "exec"),
        ("child", none, "", "{\"subagent\":\"review\"}"),
        ("app", none, "", "vscode"),
    ];
    let _db = threads(&codex, &kinds);
    let print = tmp.path().join("print.jsonl");
    let sdk = json!({"rowSource":"local", "promptSource":"sdk"});
    fs::write(&print, claude("user", "a", "", json!("review this"), sdk)).unwrap();
    let terminal = tmp.path().join("terminal.jsonl");
    let cli = json!({"type":"attachment", "uuid":"n", "entrypoint":"cli"});
    fs::write(&terminal, format!("{cli}\n")).unwrap();
    let env = env(&state, &codex);
    for (sessions, chosen, reason) in [
        (
            &["exec", "child", "print"][..],
            "claude session print,",
            "although it and the other 2 most recent ones are recorded as headless",
        ),
        (
            &["app", "exec"],
            "codex session app,",
            "the latest of the 4 most recent sessions here not recorded as headless",
        ),
        (
            &["typed", "app", "exec", "child", "print"],
            "codex session typed,",
            "whose provider records interactive use",
        ),
        (&["terminal", "exec"], "claude session terminal,", ""),
    ] {
        for session in sessions {
            let (provider, log) = match *session {
                "print" => ("claude", Some(&print)),
                "terminal" => ("claude", Some(&terminal)),
                _ => ("codex", None),
            };
            submit(provider, session, log.map(PathBuf::as_path), session, &env);
        }
        let out = start("claude", "new", "startup", &env);
        assert!(out.contains(&format!("is {chosen}")), "{out}");
        assert!(out.contains(reason), "{out}");
        if chosen.contains("typed") {
            assert!(out.contains("Active codex source unavailable"));
            for other in [
                "claude print (headless), 2",
                "codex child (headless), 2",
                "codex exec (headless), 3",
            ] {
                assert!(out.contains(&format!("Other session here: {other} captured inputs")));
            }
            assert!(!out.contains("codex app ("));
        }
    }
}

mod base_output;
