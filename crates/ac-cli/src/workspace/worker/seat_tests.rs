use super::*;
use serde_json::json;

#[test]
fn candidates_read_the_shared_selection_rows_in_order() {
    let view = json!({
        "selection":[
            {"task":"wb-ready","candidate":true,"blocked":[]},
            {"task":"wb-taken","candidate":false,"blocked":[{"code":"taken","detail":"s1"}]},
            {"task":"wb-second","candidate":true,"blocked":[]}
        ]
    });
    assert_eq!(candidates(&view, "main-1"), vec!["wb-ready", "wb-second"]);
    assert!(!crate::workspace::worker::selection::landing_blocked(&view));
}

#[test]
fn landing_full_is_a_shared_ground_not_a_repository_wide_drop() {
    let view = json!({
        "selection":[
            {"task":"only-ac","candidate":false,"repository":"ac",
             "blocked":[{"code":"landing_full","detail":"three landings wait"}]}
        ]
    });
    let db = Connection::open_in_memory().unwrap();
    assert_eq!(available(&view, "main-1", &db).unwrap(), (Vec::new(), true));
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

#[test]
fn prose_words_do_not_reorder_candidates() {
    let view = json!({
        "selection":[
            {"task":"a-backend","candidate":true,"rank":1,"blocked":[]},
            {"task":"z-screen","candidate":true,"rank":2,"blocked":[]}
        ]
    });
    assert_eq!(candidates(&view, "main"), vec!["a-backend", "z-screen"]);
}

#[test]
fn board_reason_names_only_an_unambiguous_shared_start_hold() {
    let view = json!({
        "journal":{"tasks":[{"state":{"phase":"ready"}}]},
        "selection":[{"task":"t","phase":"ready","candidate":false,
            "blocked":[{"code":"start_held","detail":"slot_held t: w1 in slot 1"}]}]
    });
    assert_eq!(
        super::seat_idle::board_reason(&view, false),
        "slot_held t: w1 in slot 1"
    );
    let view = json!({
        "journal":{"tasks":[{"state":{"phase":"ready"}}]},
        "selection":[{"task":"t","phase":"ready","candidate":false,
            "blocked":[{"code":"start_held","detail":"slot_held t: w1 in slot 1"}]},
            {"task":"u","phase":"ready","candidate":false,
             "blocked":[{"code":"question","detail":"open"}]}]
    });
    assert_eq!(
        super::seat_idle::board_reason(&view, false),
        "ready_blocked: 1 ready, none startable here"
    );
}
