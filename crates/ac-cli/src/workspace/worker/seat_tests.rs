use super::*;
use crate::workspace::worker::seat_backoff::backoff_delay;
use serde_json::json;

#[test]
fn candidate_needs_ready_untaken_unheld_unanswered_and_open_goal_routing_is_free() {
    let mut view = json!({
        "journal": {"tasks": [
            {"id": "wb-ready", "state": {"phase": "ready", "generation": 1}, "current_sortie": null, "mission": "m1", "latest_report": null},
            {"id": "ws-state-build-0123456789abcdef0123456789abcdef", "state": {"phase": "ready", "generation": 1}, "current_sortie": null, "mission": "m1", "latest_report": null},
            {"id": "wb-taken", "state": {"phase": "ready", "generation": 1}, "current_sortie": "s1", "mission": "m1", "latest_report": null},
            {"id": "wb-held", "state": {"phase": "ready", "generation": 1}, "current_sortie": null, "mission": "m1", "latest_report": null},
            {"id": "wb-asked", "state": {"phase": "ready", "generation": 1}, "current_sortie": null, "mission": "m1", "latest_report": null},
            {"id": "wb-routed", "state": {"phase": "ready", "generation": 1}, "current_sortie": null, "mission": "m1", "latest_report": null},
            {"id": "wb-main", "state": {"phase": "ready", "generation": 1}, "current_sortie": null, "mission": "m1", "latest_report": null},
            {"id": "wb-ended", "state": {"phase": "ready", "generation": 1}, "current_sortie": null, "mission": "m1", "latest_report": null},
        ]},
        "threads": [
            {"id": "th-ready", "target": {"kind": "task", "id": "wb-ready"}, "session": null, "hold_seconds": 0},
            {"id": "th-perf", "target": {"kind": "task", "id": "ws-state-build-0123456789abcdef0123456789abcdef"}, "session": null, "hold_seconds": 0},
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
                {"task": "ws-state-build-0123456789abcdef0123456789abcdef", "undecided": false},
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
    let db = Connection::open_in_memory().unwrap();
    assert!(!landing_full(&db).unwrap());
    db.execute_batch(r#"CREATE TABLE landing_progress(task TEXT, report TEXT,status TEXT);
        CREATE TABLE landing_install_fence(task TEXT,report TEXT);
        CREATE TABLE tasks(id TEXT,document TEXT);
        INSERT INTO landing_progress VALUES('a','a','active'),('b','b','active'),('c','c','active'),('d','d','active'),('e','e','active');
        INSERT INTO tasks SELECT task,json_object('state',json_object('phase','reported'),'latest_report',report) FROM landing_progress;"#).unwrap();
    crate::workspace::landing::checks::prepare(&db).unwrap();
    db.execute_batch(r#"INSERT INTO landing_checks VALUES('a','{'),('b','{"ready":false}'),('c','{"ready":true}'),('d','{"ready":true}');"#).unwrap();
    assert!(!landing_full(&db).unwrap());
    db.execute("INSERT INTO landing_install_fence VALUES('e','e')", [])
        .unwrap();
    assert!(available(&view, "main-1", &db).unwrap().1);
    view["journal"]["tasks"][0]["repository"] = json!("other");
    assert_eq!(
        available(&view, "main-1", &db).unwrap(),
        (vec!["wb-ready".into()], false)
    );
    db.execute(
        "UPDATE landing_progress SET status='done' WHERE task='e'",
        [],
    )
    .unwrap();
    assert!(!landing_full(&db).unwrap());
    db.execute(
        "UPDATE landing_progress SET status='active' WHERE task='e'",
        [],
    )
    .unwrap();
    db.execute(
        "UPDATE tasks SET document=json_set(document,'$.latest_report','replacement') WHERE id='e'",
        [],
    )
    .unwrap();
    assert!(!landing_full(&db).unwrap());
}

#[test]
fn refused_backoff_is_per_task_and_resets_with_the_basis() {
    let store = tempfile::tempdir().unwrap();
    assert!(seat_cooldown(store.path(), "task", "").is_none());
    seat_backoff_set(
        store.path(),
        "task",
        "",
        "Slot 1 could not be prepared\nSlot 2 could not",
    );
    let (_, cause) = seat_cooldown(store.path(), "task", "").unwrap();
    assert_eq!(cause, " after: Slot 1 could not be prepared");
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
    let root = tempfile::tempdir().unwrap();
    let key = root.path().join("absent.key").display().to_string();
    for name in ["AC_STORE", "STORE"] {
        let file = std::collections::BTreeMap::from([
            ("AC_SEAT_KEY".to_owned(), key.clone()),
            ("AC_SEAT_TARGET".to_owned(), "%1".to_owned()),
            ("AC_WORKER_RESUME_KEY".to_owned(), key.clone()),
            ("AC_WORKER_RESUME_TARGET".to_owned(), "%1".to_owned()),
            (name.to_owned(), root.path().display().to_string()),
        ]);
        let problems = seat_settings::init_problems_with(&file, || Ok(()));
        assert!(!problems.iter().any(|p| p.contains("MISSING STORE")));
    }
}
