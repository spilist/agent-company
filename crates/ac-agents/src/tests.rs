use super::*;
use serde_json::json;

#[test]
fn only_a_user_event_of_a_known_adapter_is_a_source() {
    let event = |role: &str| -> Event {
        let record = json!({"payload":{"uuid":"u", "sessionId":"s", "origin":{"kind":"human"}}});
        serde_json::from_value(json!({"id":"e", "timestamp":"t", "kind":"message", "role":role, "origin":"user", "content":[], "record":record})).unwrap()
    };
    assert!(citable(Some("claude"), &event("user")) && citable(None, &event("user")));
    assert!(!citable(Some("claude"), &event("assistant")));
    assert!(!citable(Some("absent"), &event("user")));
    assert_eq!(marks(Some("absent"), &event("user")), Marks::default());
    assert!(
        record(
            Some("absent"),
            &json!({"type":"session_meta", "payload":{"id":"s"}})
        )
        .is_err()
    );
}

#[test]
fn the_codex_adapter_answers_from_its_own_home_and_waits_once_on_a_locked_one() {
    let tmp = tempfile::tempdir().unwrap();
    let (home, own) = (tmp.path().join("home"), tmp.path().join("own"));
    for (folder, path) in [
        (home.join(".codex"), "/from-home"),
        (own.clone(), "/from-own"),
    ] {
        std::fs::create_dir_all(&folder).unwrap();
        let state = rusqlite::Connection::open(folder.join("state_5.sqlite")).unwrap();
        let rows = format!(
            "CREATE TABLE threads(id TEXT, rollout_path TEXT); INSERT INTO threads VALUES ('s', '{path}')"
        );
        state.execute_batch(&rows).unwrap();
    }
    let mut vars = Vars::from([("HOME".into(), home.into())]);
    let located = |vars: &Vars| {
        agent("codex")
            .unwrap()
            .locate(vars, "s", Some("/given"))
            .path
    };
    assert_eq!(located(&vars), Some("/from-home".into()));
    vars.insert("CODEX_HOME".into(), own.clone().into());
    assert_eq!(located(&vars), Some("/from-own".into()));
    assert_eq!(located(&Vars::new()), None);
    let writer = rusqlite::Connection::open(own.join("state_5.sqlite")).unwrap();
    writer.execute_batch("BEGIN EXCLUSIVE").unwrap();
    let started = std::time::Instant::now();
    assert_eq!(located(&vars), None);
    let waited = started.elapsed().as_millis();
    assert!(
        (2900..4900).contains(&waited),
        "one wait of three seconds, not {waited} ms"
    );
}

#[test]
fn a_claude_code_session_is_interactive_headless_or_of_no_known_kind() {
    let kind = |fields: Value| {
        let mut row = json!({"type":"user", "uuid":"a", "message":{"content":"prompt"}});
        row.as_object_mut()
            .unwrap()
            .extend(fields.as_object().unwrap().clone());
        agent("claude").unwrap().turns(&[row]).1
    };
    assert_eq!(kind(json!({"entrypoint":"cli"})), Some("interactive"));
    assert_eq!(kind(json!({"promptSource":"sdk"})), Some("headless"));
    assert_eq!(
        (kind(json!({})), kind(json!({"type":"assistant"}))),
        (None, None)
    );
}

#[test]
fn a_hook_event_has_one_shape_and_the_rest_is_ignored() {
    let hook = |event: Value| hook(&event);
    assert_eq!(
        hook(json!({"hook_event_name":"SubagentStop"})).unwrap(),
        None
    );
    let mid = |name: &str, more: Value| {
        let mut event = json!({"hook_event_name":name, "session_id":"s"});
        event
            .as_object_mut()
            .unwrap()
            .extend(more.as_object().unwrap().clone());
        let hook = hook(event).unwrap().unwrap();
        (hook.moment, hook.subagent)
    };
    assert_eq!(mid("Stop", json!({})), (Moment::Stop, false));
    assert_eq!(mid("PostToolBatch", json!({})), (Moment::Boundary, false));
    assert_eq!(
        mid("PostToolBatch", json!({"agent_id":"a"})),
        (Moment::Boundary, true)
    );
    assert!(hook(json!({"hook_event_name":"Stop"})).is_err());
    let other = hook(json!({"hook_event_name":"SessionStart", "source":"other"})).unwrap();
    assert_eq!(other.unwrap().moment, Moment::Other);
    let unfilled = hook(json!({"hook_event_name":"UserPromptSubmit", "session_id":"s"}));
    assert_eq!(unfilled.unwrap().unwrap().prompt, None);
    assert!(hook(json!({"hook_event_name":"SessionStart", "source":"clear"})).is_err());
    let prompt = json!({"hook_event_name":"UserPromptSubmit", "session_id":"s", "turn_id":"t", "prompt":"p", "transcript_path":""});
    let expected = Hook {
        moment: Moment::Prompt,
        session: "s".into(),
        turn: "t".into(),
        prompt: Some("p".into()),
        transcript: None,
        subagent: false,
    };
    assert_eq!(hook(prompt).unwrap(), Some(expected));
    let compact = json!({"hook_event_name":"SessionStart", "source":"compact", "session_id":"s", "prompt":"p", "transcript_path":"/log"});
    let compact = hook(compact).unwrap().unwrap();
    assert_eq!((compact.moment, compact.prompt), (Moment::Compact, None));
    assert_eq!(compact.transcript.as_deref(), Some("/log"));
}

#[test]
fn an_interactive_start_never_asks_and_has_no_sandbox() {
    let start = |name: &str| {
        let adapter = agent(name).unwrap();
        let start = adapter.interactive("/slot/tree".as_ref(), "/p".as_ref());
        let argv: Vec<_> = start
            .argv
            .iter()
            .map(|part| part.to_str().unwrap())
            .collect();
        (start.cwd, argv.join(" "), adapter.exit())
    };
    let (cwd, argv, exit) = start("claude");
    assert_eq!((cwd, exit), ("/slot/tree".into(), "/exit"));
    assert_eq!(
        argv,
        "claude --dangerously-skip-permissions Read the file /p and do what it says."
    );
    let (cwd, argv, _) = start("codex");
    assert_eq!(cwd, std::path::PathBuf::from("/slot"));
    assert_eq!(
        argv,
        r#"codex --no-daemon --no-alt-screen --dangerously-bypass-approvals-and-sandbox -c tui.terminal_title=["spinner","run-state","thread-id"] Read the file /p and do what it says."#
    );
}

#[test]
fn hook_output_is_context_named_for_its_moment_and_never_a_decision() {
    let claude = agent("claude").unwrap();
    for (moment, name) in [(Moment::Boundary, "PostToolBatch"), (Moment::Stop, "Stop")] {
        let output: Value = serde_json::from_str(&claude.render(moment, None, Some("w"))).unwrap();
        let context = json!({"hookEventName":name, "additionalContext":"w"});
        assert_eq!(output, json!({"hookSpecificOutput":context}));
    }
    let warned = claude.render(Moment::Prompt, Some("warning"), None);
    assert_eq!(warned, "{\"systemMessage\":\"warning\"}\n");
    let limits = (claude.limit(), agent("codex").unwrap().limit());
    assert_eq!(limits, (Some(10_000), None));
}

#[test]
fn folder_trust_dialogs_are_distinguished_from_other_questions() {
    let codex = crate::agent("codex").unwrap();
    assert!(codex.trust_prompt("Trust this folder?\nCodex can read, edit, and run files here"));
    assert!(!codex.trust_prompt("Do you want to run this command?"));
    let claude = crate::agent("claude").unwrap();
    assert!(claude.trust_prompt("Yes, I trust this folder and its repository\nNo, exit"));
    assert!(!claude.trust_prompt("If you trust this folder, reload the window"));
}

#[test]
fn codex_message_origin_is_independent_of_words() {
    let message = |origin: &str, text: &str| {
        json!({
            "type":"response_item","payload":{"type":"message","role":"user",
            "content":[{"type":"input_text","text":text}],
            "internal_chat_message_metadata_passthrough":{"content_item_metadata":[{"provenance":{"type":origin}}]}}
        })
    };
    let records = [
        message("user", "<environment_context> is the tag I want to discuss"),
        message("harness", "I agree."),
    ];
    let (shown, _) = agent("codex").unwrap().turns(&records);
    assert_eq!(shown.len(), 1);
    assert_eq!(shown[0].origin, "user");
    assert!(shown[0].text.starts_with("<environment_context>"));
}
