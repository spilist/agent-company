use crate::fresh_helpers::*;
use serde_json::{Value, json};

#[test]
fn cli_statements_catch_up_same_turn_inputs_and_report_freshness() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    let store = root.join("store");
    let state = state(root);
    let log = root.join("main.jsonl");
    write_log(&log, &[typed(SESSION, "a-1", 5, "First in the second.")]);
    run_import(&store, &log);
    deliveries(&store, &[]);
    write_log(
        &log,
        &[
            typed(SESSION, "a-1", 5, "First in the second."),
            typed(SESSION, "a-2", 5, "Second in the same turn."),
        ],
    );
    hook_row(
        &state,
        SESSION,
        "claude",
        Some(log.to_str().unwrap()),
        Some(at(5)),
        "First in the second.",
    );
    hook_row(
        &state,
        SESSION,
        "claude",
        Some(log.to_str().unwrap()),
        Some(at(5)),
        "Second in the same turn.",
    );
    let shown = status(&store, &state, SESSION);
    assert_eq!(events(&shown), ["a-1", "a-2"], "{shown}");
    assert_eq!(shown["freshness"]["captured_later"], 0, "{shown}");
    assert_eq!(
        shown["freshness"]["read_through"],
        "2026-12-08T00:00:05.000Z"
    );
    assert_eq!(shown["freshness"]["sources"][0]["agent"], "claude");
    assert_eq!(
        shown["freshness"]["sources"][0]["log"],
        log.to_str().unwrap()
    );
    assert_eq!(shown["freshness"]["sources"][0]["import"], "imported");
    assert_eq!(shown["freshness"]["deliveries_read"], true);
    assert_eq!(shown["freshness"]["unread"], json!([]));
    let legacy = ac(
        &store,
        &state,
        SESSION,
        &["--json", "--deliveries", store.to_str().unwrap()],
    );
    assert!(legacy.status.success());
    let legacy: Value = serde_json::from_slice(&legacy.stdout).unwrap();
    assert_eq!(legacy.as_array().unwrap().len(), 2);
    assert_eq!(legacy[1]["text"], "Second in the same turn.");
    assert!(legacy.get("freshness").is_none());
}

#[test]
fn cli_statements_surface_same_length_and_shorter_rewrites_and_keep_history() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    let store = root.join("store");
    let state = state(root);
    let log = root.join("main.jsonl");
    write_log(&log, &[typed(SESSION, "a-1", 1, "First words here.")]);
    run_import(&store, &log);
    deliveries(&store, &[]);
    let source = log.to_str().unwrap();
    hook_row(
        &state,
        SESSION,
        "claude",
        Some(source),
        Some(at(1)),
        "First words here.",
    );
    write_log(&log, &[typed(SESSION, "b-1", 2, "Other words here.")]);
    hook_row(
        &state,
        SESSION,
        "claude",
        Some(source),
        Some(at(2)),
        "Other words here.",
    );
    let same_length = status(&store, &state, SESSION);
    assert_eq!(events(&same_length), ["a-1", "b-1"], "{same_length}");
    assert_eq!(same_length["freshness"]["captured_later"], 0);
    assert_eq!(same_length["freshness"]["sources"][0]["import"], "imported");
    write_log(&log, &[typed(SESSION, "c-1", 3, "Short.")]);
    hook_row(
        &state,
        SESSION,
        "claude",
        Some(source),
        Some(at(3)),
        "Short.",
    );
    let shorter = status(&store, &state, SESSION);
    assert_eq!(events(&shorter), ["a-1", "b-1", "c-1"], "{shorter}");
    assert_eq!(shorter["freshness"]["captured_later"], 0);
    assert_eq!(shorter["freshness"]["sources"][0]["import"], "imported");
}

#[test]
fn cli_statements_reconcile_repeated_speech_one_to_one() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    let store = root.join("store");
    let state = state(root);
    let log = root.join("main.jsonl");
    write_log(
        &log,
        &[
            typed(SESSION, "a-1", 5, "Same words."),
            typed(SESSION, "a-2", 6, "Same words."),
        ],
    );
    deliveries(&store, &[]);
    hook_row(
        &state,
        SESSION,
        "claude",
        Some(log.to_str().unwrap()),
        Some(at(5)),
        "Same words.",
    );
    hook_row(
        &state,
        SESSION,
        "claude",
        Some(log.to_str().unwrap()),
        Some(at(6)),
        "Same words.",
    );
    let shown = status(&store, &state, SESSION);
    assert_eq!(events(&shown), ["a-1", "a-2"], "{shown}");
    assert_eq!(shown["freshness"]["captured_later"], 0, "{shown}");
}
