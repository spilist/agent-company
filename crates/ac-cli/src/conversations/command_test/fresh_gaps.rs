use crate::fresh_helpers::*;
use serde_json::Value;
use std::{fs, process::Command};

#[test]
fn cli_statements_report_unknown_gaps_and_keep_archived_statements_readable() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    let store = root.join("store");
    let state = state(root);
    let log = root.join("main.jsonl");
    write_log(&log, &[typed(SESSION, "a-1", 1, "Archived words.")]);
    run_import(&store, &log);
    deliveries(&store, &[]);
    let source = log.to_str().unwrap();
    let assert_unknown = |shown: &Value, reason: &str| {
        assert_eq!(events(shown), ["a-1"], "{shown}");
        assert!(shown["freshness"]["captured_later"].is_null(), "{shown}");
        let unread = shown["freshness"]["unread"].as_array().unwrap();
        assert!(
            unread
                .iter()
                .any(|row| row.as_str().unwrap().contains(reason)),
            "{shown}"
        );
    };
    assert_unknown(&status(&store, &state, SESSION), "capture store is absent");
    let empty = open_hook(&state);
    drop(empty);
    assert_unknown(
        &status(&store, &state, SESSION),
        "no prompt capture is recorded",
    );
    hook_row(&state, SESSION, "claude", None, Some(at(5)), "No source.");
    assert_unknown(&status(&store, &state, SESSION), "no recorded source log");
    std::fs::remove_file(state.join("agent-company/codex-inputs.sqlite3")).unwrap();
    hook_row(
        &state,
        SESSION,
        "claude",
        Some(source),
        Some(at(1)),
        "Archived words.",
    );
    {
        let db = open_hook(&state);
        db.execute(
            "INSERT INTO input_gap(provider,session,checkout,goal,at) VALUES ('claude',?1,'/work','',10)",
            [SESSION],
        )
        .unwrap();
    }
    assert_unknown(&status(&store, &state, SESSION), "missing-prompt gap");
    std::fs::remove_file(state.join("agent-company/codex-inputs.sqlite3")).unwrap();
    hook_row(
        &state,
        SESSION,
        "claude",
        Some(root.join("missing.jsonl").to_str().unwrap()),
        Some(at(5)),
        "Missing source.",
    );
    assert_unknown(&status(&store, &state, SESSION), "unavailable");
    std::fs::remove_file(state.join("agent-company/codex-inputs.sqlite3")).unwrap();
    hook_row(
        &state,
        SESSION,
        "claude",
        Some(source),
        Some(at(1)),
        "Archived words.",
    );
    let partial = format!(
        "{}\n{{\"type\":\"user\"",
        serde_json::to_string(&typed(SESSION, "a-1", 1, "Archived words.")).unwrap()
    );
    fs::write(&log, partial).unwrap();
    assert_unknown(&status(&store, &state, SESSION), "deferred bytes");
    write_log(&log, &[typed(SESSION, "a-1", 1, "Archived words.")]);
    hook_row(
        &state,
        SESSION,
        "claude",
        Some(source),
        Some(at(10)),
        "Hook only words.",
    );
    assert_unknown(&status(&store, &state, SESSION), "could not be matched");
    std::fs::remove_file(state.join("agent-company/codex-inputs.sqlite3")).unwrap();
    hook_row(
        &state,
        SESSION,
        "claude",
        Some(source),
        Some(at(1)),
        "Different words in the same second.",
    );
    assert_unknown(&status(&store, &state, SESSION), "could not be matched");
    std::fs::remove_file(state.join("agent-company/codex-inputs.sqlite3")).unwrap();
    hook_row(
        &state,
        SESSION,
        "claude",
        Some(source),
        Some(at(1)),
        "Archived words.",
    );
    hook_row(
        &state,
        SESSION,
        "claude",
        Some(source),
        Some(at(1)),
        "Archived words.",
    );
    assert_unknown(&status(&store, &state, SESSION), "could not be matched");
    std::fs::remove_file(store.join("journal.sqlite3")).unwrap();
    std::fs::remove_file(state.join("agent-company/codex-inputs.sqlite3")).unwrap();
    hook_row(
        &state,
        SESSION,
        "claude",
        Some(source),
        Some(at(1)),
        "Archived words.",
    );
    assert_unknown(&status(&store, &state, SESSION), "delivery table");
    let output = ac(
        &store,
        &state,
        SESSION,
        &["--deliveries", store.to_str().unwrap()],
    );
    assert!(output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("Coverage unknown"));
}

#[test]
fn cli_statements_catch_import_conflicts_and_keep_printing_old_statements() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    let store = root.join("store");
    let state = state(root);
    let log = root.join("main.jsonl");
    write_log(&log, &[typed(SESSION, "a-1", 1, "Old words.")]);
    run_import(&store, &log);
    deliveries(&store, &[]);
    hook_row(
        &state,
        SESSION,
        "claude",
        Some(log.to_str().unwrap()),
        Some(at(1)),
        "Old words.",
    );
    write_log(&log, &[typed(SESSION, "a-1", 1, "New words.")]);
    let output = ac(
        &store,
        &state,
        SESSION,
        &["--status", "--deliveries", store.to_str().unwrap()],
    );
    assert!(output.status.success());
    let shown: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(events(&shown), ["a-1"], "{shown}");
    assert_eq!(shown["statements"][0]["text"], "Old words.");
    assert!(shown["freshness"]["captured_later"].is_null(), "{shown}");
    assert_eq!(shown["freshness"]["sources"][0]["import"], "failed");
    assert!(
        String::from_utf8_lossy(&output.stderr).contains("Coverage unknown"),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn cli_statements_keep_past_mains_multiple_sources_and_exclude_deliveries() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    let store = root.join("store");
    let state = state(root);
    let old_log = root.join("old.jsonl");
    let new_log = root.join("new.jsonl");
    write_log(&old_log, &[typed(SESSION, "a-1", 1, "To old main.")]);
    write_log(&new_log, &[typed(OTHER, "b-1", 10, "To new main.")]);
    deliveries(&store, &[("delivery-a", SESSION)]);
    hook_row(
        &state,
        SESSION,
        "claude",
        Some(old_log.to_str().unwrap()),
        Some(at(1)),
        "To old main.",
    );
    hook_row(
        &state,
        OTHER,
        "claude",
        Some(new_log.to_str().unwrap()),
        Some(at(10)),
        "To new main.",
    );
    let new_main = status(&store, &state, OTHER);
    assert_eq!(events(&new_main), ["b-1"], "{new_main}");
    assert_eq!(new_main["freshness"]["captured_later"], 0);
    let old_main = status(&store, &state, SESSION);
    assert_eq!(events(&old_main), ["a-1"], "{old_main}");
    assert_eq!(old_main["freshness"]["captured_later"], 0);
    let second_log = root.join("old-extra.jsonl");
    write_log(&second_log, &[typed(SESSION, "a-2", 5, "Extra log.")]);
    hook_row(
        &state,
        SESSION,
        "claude",
        Some(second_log.to_str().unwrap()),
        Some(at(5)),
        "Extra log.",
    );
    let multi = status(&store, &state, SESSION);
    assert_eq!(events(&multi), ["a-1", "a-2"], "{multi}");
    assert_eq!(multi["freshness"]["sources"].as_array().unwrap().len(), 2);
    assert_eq!(multi["freshness"]["captured_later"], 0);
    let delivery = notice("delivery-a");
    write_log(
        &old_log,
        &[
            typed(SESSION, "a-1", 1, "To old main."),
            typed(SESSION, "delivery-row", 3, &delivery),
        ],
    );
    hook_row(
        &state,
        SESSION,
        "claude",
        Some(old_log.to_str().unwrap()),
        Some(at(3)),
        &delivery,
    );
    let mixed = status(&store, &state, SESSION);
    assert_eq!(events(&mixed), ["a-1", "a-2"], "{mixed}");
    assert_eq!(mixed["freshness"]["captured_later"], 0);
}

#[test]
fn two_concurrent_cli_reads_import_one_extension_without_conflict_or_false_zero() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    let store = root.join("store");
    let state = state(root);
    let log = root.join("main.jsonl");
    write_log(&log, &[typed(SESSION, "a-1", 1, "First.")]);
    run_import(&store, &log);
    deliveries(&store, &[]);
    write_log(
        &log,
        &[
            typed(SESSION, "a-1", 1, "First."),
            typed(SESSION, "a-2", 2, "Second."),
        ],
    );
    hook_row(
        &state,
        SESSION,
        "claude",
        Some(log.to_str().unwrap()),
        Some(at(1)),
        "First.",
    );
    hook_row(
        &state,
        SESSION,
        "claude",
        Some(log.to_str().unwrap()),
        Some(at(2)),
        "Second.",
    );
    let spawn_command = || {
        Command::new(env!("CARGO_BIN_EXE_ac"))
            .args(["conversations", "statements"])
            .arg(&store)
            .arg(SESSION)
            .args(["--status", "--deliveries", store.to_str().unwrap()])
            .env("HOME", &state)
            .env("XDG_STATE_HOME", &state)
            .env_remove("AC_CONTEXT_GOAL")
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .unwrap()
    };
    let first = spawn_command();
    let second = spawn_command();
    for child in [first, second] {
        let output = child.wait_with_output().unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let shown: Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(events(&shown), ["a-1", "a-2"], "{shown}");
        if shown["freshness"]["captured_later"].is_null() {
            assert!(!shown["freshness"]["unread"].as_array().unwrap().is_empty());
        } else {
            assert_eq!(shown["freshness"]["captured_later"], 0);
        }
    }
}
