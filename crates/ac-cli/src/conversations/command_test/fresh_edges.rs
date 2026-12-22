use crate::fresh_helpers::*;
use serde_json::{Value, json};
use std::{fs, process::Command};

#[test]
fn old_hook_schema_reports_unknown_without_hiding_archived_statements() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    let store = root.join("store");
    let state = state(root);
    let log = root.join("main.jsonl");
    write_log(&log, &[typed(SESSION, "a-1", 1, "Archived words.")]);
    run_import(&store, &log);
    deliveries(&store, &[]);
    let db = rusqlite::Connection::open(state.join("agent-company/codex-inputs.sqlite3")).unwrap();
    db.execute_batch(
        "CREATE TABLE input_event (
            id INTEGER PRIMARY KEY, session TEXT NOT NULL, turn TEXT NOT NULL, text TEXT NOT NULL
         );
         INSERT INTO input_event(session,turn,text) VALUES ('00000000-0000-4000-8000-000000000001','t','Old input');",
    )
    .unwrap();
    let shown = status(&store, &state, SESSION);
    assert_eq!(events(&shown), ["a-1"], "{shown}");
    assert!(shown["freshness"]["captured_later"].is_null(), "{shown}");
    let unread = shown["freshness"]["unread"].as_array().unwrap();
    assert!(
        unread
            .iter()
            .any(|row| row.as_str().unwrap().contains("predates source capture")),
        "{shown}"
    );
    assert!(shown["freshness"].get("session").is_none(), "{shown}");
}

#[test]
fn wrong_agent_snapshot_reports_unknown_instead_of_fresh() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    let store = root.join("store");
    let state = state(root);
    let log = root.join("main.jsonl");
    write_log(&log, &[typed(SESSION, "a-1", 1, "Claude words.")]);
    run_import(&store, &log);
    deliveries(&store, &[]);
    let db = rusqlite::Connection::open(store.join("conversations.sqlite3")).unwrap();
    db.execute("UPDATE snapshots SET agent='codex'", [])
        .unwrap();
    hook_row(
        &state,
        SESSION,
        "claude",
        Some(log.to_str().unwrap()),
        Some(at(1)),
        "Claude words.",
    );
    let shown = status(&store, &state, SESSION);
    assert!(events(&shown).is_empty(), "{shown}");
    assert!(shown["freshness"]["captured_later"].is_null(), "{shown}");
    let unread = shown["freshness"]["unread"].as_array().unwrap();
    assert!(
        unread
            .iter()
            .any(|row| row.as_str().unwrap().contains("did not match")),
        "{shown}"
    );
}

#[test]
fn malformed_complete_record_keeps_old_statements_and_reports_unknown() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    let store = root.join("store");
    let state = state(root);
    let log = root.join("main.jsonl");
    write_log(&log, &[typed(SESSION, "a-1", 1, "Archived words.")]);
    run_import(&store, &log);
    deliveries(&store, &[]);
    hook_row(
        &state,
        SESSION,
        "claude",
        Some(log.to_str().unwrap()),
        Some(at(1)),
        "Archived words.",
    );
    fs::write(
        &log,
        format!(
            "{}\nnot-json\n",
            serde_json::to_string(&typed(SESSION, "a-1", 1, "Archived words.")).unwrap()
        ),
    )
    .unwrap();
    let output = ac(
        &store,
        &state,
        SESSION,
        &["--status", "--deliveries", store.to_str().unwrap()],
    );
    assert!(output.status.success());
    let shown: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(events(&shown), ["a-1"], "{shown}");
    assert!(shown["freshness"]["captured_later"].is_null(), "{shown}");
    assert!(
        String::from_utf8_lossy(&output.stderr).contains("Coverage unknown"),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn slash_surface_text_does_not_certify_an_orphan_hook_prompt_as_fresh() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    let store = root.join("store");
    let state = state(root);
    let log = root.join("main.jsonl");
    write_log(
        &log,
        &[typed(SESSION, "a-1", 5, "Use /relieve now in prose.")],
    );
    run_import(&store, &log);
    deliveries(&store, &[]);
    hook_row(
        &state,
        SESSION,
        "claude",
        Some(log.to_str().unwrap()),
        Some(at(6)),
        "/relieve Take main.",
    );
    let shown = status(&store, &state, SESSION);
    assert_eq!(events(&shown), ["a-1"], "{shown}");
    assert!(shown["freshness"]["captured_later"].is_null(), "{shown}");
    let unread = shown["freshness"]["unread"].as_array().unwrap();
    assert!(
        unread
            .iter()
            .any(|row| row.as_str().unwrap().contains("could not be matched")),
        "{shown}"
    );
}

#[test]
fn warnings_and_status_reasons_do_not_include_original_text() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    let store = root.join("store");
    let state = state(root);
    let log = root.join("main.jsonl");
    write_log(&log, &[typed(SESSION, "a-1", 1, "Archived private words.")]);
    run_import(&store, &log);
    deliveries(&store, &[]);
    hook_row(
        &state,
        SESSION,
        "claude",
        Some(root.join("absent.jsonl").to_str().unwrap()),
        Some(at(9)),
        "Private hook words.",
    );
    let output = ac(
        &store,
        &state,
        SESSION,
        &["--status", "--deliveries", store.to_str().unwrap()],
    );
    assert!(output.status.success());
    let shown: Value = serde_json::from_slice(&output.stdout).unwrap();
    let freshness = serde_json::to_string(&shown["freshness"]).unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    for text in ["Private hook words.", "Archived private words."] {
        assert!(!freshness.contains(text), "{freshness}");
        assert!(!stderr.contains(text), "{stderr}");
        assert!(
            !shown["statements"]
                .to_string()
                .contains("Private hook words.")
        );
    }
}

#[test]
fn codex_log_from_hook_source_catches_up_through_the_same_path() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    let store = root.join("store");
    let state = state(root);
    let log = root.join("codex.jsonl");
    let session = "codex-session";
    let rows = [
        json!({"type": "session_meta", "payload": {"id": session}}),
        json!({
            "type": "response_item",
            "timestamp": "2026-12-08T00:00:05.000Z",
            "payload": {
                "type": "message", "role": "user", "id": "c-1",
                "content": [{"type": "input_text", "text": "Codex statement."}],
                "internal_chat_message_metadata_passthrough": {
                    "content_item_metadata": [{"provenance": {"type": "user"}}]
                }
            }
        }),
    ];
    write_log(&log, &rows);
    deliveries(&store, &[]);
    hook_row(
        &state,
        session,
        "codex",
        Some(log.to_str().unwrap()),
        Some(at(5)),
        "Codex statement.",
    );
    let output = Command::new(env!("CARGO_BIN_EXE_ac"))
        .args(["conversations", "statements"])
        .arg(&store)
        .arg(session)
        .args(["--status", "--deliveries", store.to_str().unwrap()])
        .env("HOME", &state)
        .env("XDG_STATE_HOME", &state)
        .env_remove("AC_CONTEXT_GOAL")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let shown: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(events(&shown), ["c-1"], "{shown}");
    assert_eq!(shown["freshness"]["captured_later"], 0, "{shown}");
    assert_eq!(shown["freshness"]["sources"][0]["agent"], "codex");
}

#[test]
fn isolated_receipts_require_dates_and_overlapping_capture_evidence() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    let store = root.join("store");
    let state_a = state(root);
    let log = root.join("main.jsonl");
    write_log(&log, &[typed(SESSION, "a-1", 1, "Archived words.")]);
    run_import(&store, &log);
    deliveries(&store, &[]);
    let source = log.to_str().unwrap();
    hook_row(
        &state_a,
        SESSION,
        "claude",
        Some(source),
        Some(at(0) + 120),
        "Archived words.",
    );
    let older = status(&store, &state_a, SESSION);
    assert_eq!(events(&older), ["a-1"], "{older}");
    assert!(older["freshness"]["captured_later"].is_null(), "{older}");
    let unread = older["freshness"]["unread"].as_array().unwrap();
    assert!(
        unread
            .iter()
            .any(|row| row.as_str().unwrap().contains("could not be matched")),
        "{older}"
    );
    std::fs::remove_file(state_a.join("agent-company/codex-inputs.sqlite3")).unwrap();
    hook_row(
        &state_a,
        SESSION,
        "claude",
        Some(source),
        None,
        "Archived words.",
    );
    let undated = status(&store, &state_a, SESSION);
    assert!(
        undated["freshness"]["captured_later"].is_null(),
        "{undated}"
    );
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    let store = root.join("store");
    let state_b = state(root);
    let log = root.join("main.jsonl");
    write_log(&log, &[typed(SESSION, "a-1", 10, "Future words.")]);
    run_import(&store, &log);
    deliveries(&store, &[]);
    let source = log.to_str().unwrap();
    hook_row(
        &state_b,
        SESSION,
        "claude",
        Some(source),
        Some(at(0) - 120),
        "Future words.",
    );
    let outside = status(&store, &state_b, SESSION);
    assert!(
        outside["freshness"]["captured_later"].is_null(),
        "{outside}"
    );
    let unread = outside["freshness"]["unread"].as_array().unwrap();
    assert!(
        unread
            .iter()
            .any(|row| row.as_str().unwrap().contains("could not be matched")),
        "{outside}"
    );
    std::fs::remove_file(state_b.join("agent-company/codex-inputs.sqlite3")).unwrap();
    hook_row(
        &state_b,
        SESSION,
        "claude",
        Some(source),
        Some(at(10)),
        "Future words.",
    );
    let matched = status(&store, &state_b, SESSION);
    assert_eq!(matched["freshness"]["captured_later"], 0, "{matched}");
}
