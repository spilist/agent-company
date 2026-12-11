use super::*;
use crate::workspace::worker::seat_backoff::backoff_delay;
use serde_json::json;

#[test]
fn candidate_needs_ready_untaken_unheld_unanswered_and_open_goal_routing_is_free() {
    let view = json!({
        "journal": {"tasks": [
            {"id": "wb-ready", "state": {"phase": "ready", "generation": 1}, "current_sortie": null, "mission": "m1", "latest_report": null},
            {"id": "wb-taken", "state": {"phase": "ready", "generation": 1}, "current_sortie": "s1", "mission": "m1", "latest_report": null},
            {"id": "wb-held", "state": {"phase": "ready", "generation": 1}, "current_sortie": null, "mission": "m1", "latest_report": null},
            {"id": "wb-asked", "state": {"phase": "ready", "generation": 1}, "current_sortie": null, "mission": "m1", "latest_report": null},
            {"id": "wb-routed", "state": {"phase": "ready", "generation": 1}, "current_sortie": null, "mission": "m1", "latest_report": null},
            {"id": "wb-main", "state": {"phase": "ready", "generation": 1}, "current_sortie": null, "mission": "m1", "latest_report": null},
            {"id": "wb-ended", "state": {"phase": "ready", "generation": 1}, "current_sortie": null, "mission": "m1", "latest_report": null},
        ]},
        "threads": [
            {"id": "th-ready", "target": {"kind": "task", "id": "wb-ready"}, "session": null, "hold_seconds": 0},
            {"id": "th-taken", "target": {"kind": "task", "id": "wb-taken"}, "session": null, "hold_seconds": 0},
            {"id": "th-held", "target": {"kind": "task", "id": "wb-held"}, "session": null, "hold_seconds": 30},
            {"id": "th-asked", "target": {"kind": "task", "id": "wb-asked"}, "session": null, "hold_seconds": 0},
            {"id": "th-routed", "target": {"kind": "task", "id": "wb-routed"}, "session": "someone", "hold_seconds": 0},
            {"id": "th-main", "target": {"kind": "task", "id": "wb-main"}, "session": "main-1", "hold_seconds": 0},
            {"id": "th-ended", "target": {"kind": "task", "id": "wb-ended"}, "session": "ghost-1", "hold_seconds": 0},
        ],
        "sessions": [
            {"id": "someone"},
            {"id": "main-1"},
        ],
        "questions": [
            {"current": true, "answer": null, "thread": "th-asked", "affects": []},
        ],
        "goals": [
            {"mission": "m1", "work": [
                {"task": "wb-ready", "undecided": false},
                {"task": "wb-taken", "undecided": false},
                {"task": "wb-held", "undecided": false},
                {"task": "wb-asked", "undecided": false},
                {"task": "wb-routed", "undecided": false},
                {"task": "wb-main", "undecided": false},
                {"task": "wb-ended", "undecided": false},
            ]},
        ],
    });
    assert_eq!(
        candidates(&view, "main-1"),
        vec!["wb-ended", "wb-main", "wb-ready"]
    );
}

#[test]
fn seat_act_disabled_never_starts_even_with_work() {
    assert_eq!(
        generated::seat_act(false, false, true, true),
        generated::SeatAct::Idle
    );
}

#[test]
fn landing_outranks_start() {
    assert_ne!(
        generated::seat_act(true, true, true, true),
        generated::SeatAct::Start
    );
    assert_eq!(
        generated::seat_act(true, false, true, true),
        generated::SeatAct::Start
    );
}

fn landing_view(count: usize) -> Value {
    let tasks: Vec<Value> = (0..count)
        .map(|i| {
            json!({
                "id": format!("reported-{i}"),
                "state": {"phase": "reported"},
                "latest_report": format!("report-{i}"),
                "reports": [{"id": format!("report-{i}"), "outcome": "delivered", "commit": "abc"}],
            })
        })
        .collect();
    json!({"journal": {"tasks": tasks}})
}

#[test]
fn only_more_than_two_awaiting_reports_block_starts() {
    assert_eq!(landing_count(&landing_view(0)), 0);
    assert_eq!(landing_count(&landing_view(2)), 2);
    assert_eq!(landing_count(&landing_view(3)), 3);
    let stale = json!({"journal": {"tasks": [
        {"id": "x", "state": {"phase": "reported"}, "latest_report": "old",
         "reports": [{"id": "new", "outcome": "delivered", "commit": "abc"}]},
    ]}});
    assert_eq!(landing_count(&stale), 0);
}

#[test]
fn refused_backoff_is_per_task_and_resets_with_the_basis() {
    let store = tempfile::tempdir().unwrap();
    assert!(seat_cooldown(store.path(), "task", "").is_none());
    seat_backoff_set(store.path(), "task", "");
    assert!(seat_cooldown(store.path(), "task", "").is_some());
    assert!(seat_cooldown(store.path(), "task", "new-report").is_none());
    assert!(seat_cooldown(store.path(), "other", "").is_none());
    assert_eq!(backoff_delay(1), 8);
    assert_eq!(backoff_delay(2), 60);
    assert_eq!(backoff_delay(4), 900);
}

#[test]
fn reason_shows_its_time_and_a_missing_key_beats_a_stale_reason() {
    let store = tempfile::tempdir().unwrap();
    set_reason(store.path(), "no_work");
    let db = rusqlite::Connection::open_in_memory().unwrap();
    db.execute(
        "CREATE TABLE workspace_settings(key TEXT PRIMARY KEY, value INTEGER NOT NULL)",
        [],
    )
    .unwrap();
    let shown = status(store.path(), &db);
    assert!(shown.reason.as_deref().unwrap().starts_with("no_work (at "));
    db.execute(
        "INSERT INTO workspace_settings(key,value) VALUES('seat_loop_enabled',1)",
        [],
    )
    .unwrap();
    let shown = status(store.path(), &db);
    assert_eq!(shown.reason.as_deref(), Some("needs AC_SEAT_KEY"));
}

#[test]
fn an_ac_store_only_file_does_not_name_a_missing_store() {
    let file = std::collections::BTreeMap::from([
        ("AC_SEAT_KEY".to_owned(), "/tmp/nonexistent.key".to_owned()),
        ("AC_SEAT_TARGET".to_owned(), "%1".to_owned()),
        (
            "AC_WORKER_RESUME_KEY".to_owned(),
            "/tmp/nonexistent.key".to_owned(),
        ),
        ("AC_WORKER_RESUME_TARGET".to_owned(), "%1".to_owned()),
        ("AC_STORE".to_owned(), "/tmp/nonexistent-store".to_owned()),
    ]);
    let problems = seat_settings::init_problems(&file);
    assert!(!problems.iter().any(|p| p.contains("MISSING STORE")));
    let store_only = std::collections::BTreeMap::from([
        ("AC_SEAT_KEY".to_owned(), "/tmp/nonexistent.key".to_owned()),
        ("AC_SEAT_TARGET".to_owned(), "%1".to_owned()),
        (
            "AC_WORKER_RESUME_KEY".to_owned(),
            "/tmp/nonexistent.key".to_owned(),
        ),
        ("AC_WORKER_RESUME_TARGET".to_owned(), "%1".to_owned()),
        ("STORE".to_owned(), "/tmp/nonexistent-store".to_owned()),
    ]);
    assert!(
        !seat_settings::init_problems(&store_only)
            .iter()
            .any(|p| p.contains("MISSING STORE"))
    );
}
