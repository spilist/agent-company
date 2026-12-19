use super::backoff::{
    restart_basis, restart_limit_reason, seat_backoff_set, seat_cooldown, with_restart_limits,
};
use super::*;
use serde_json::json;

#[test]
fn candidate_needs_ready_untaken_unheld_unanswered_and_open_goal_routing_is_free() {
    let mut tasks = Vec::new();
    let mut threads = Vec::new();
    let mut work = Vec::new();
    for (id, session) in [
        ("wb-ready", None),
        ("wb-taken", None),
        ("wb-held", None),
        ("wb-asked", None),
        ("wb-affected", None),
        ("wb-undecided", None),
        ("wb-routed", Some("someone")),
        ("wb-main", Some("main-1")),
        ("wb-ended", Some("ghost-1")),
        ("ws-state-build-0123456789abcdef0123456789abcdef", None),
    ] {
        tasks.push(
            json!({"id":id,"state":{"phase":"ready","generation":1},"mission":"m1",
            "current_sortie":(id == "wb-taken").then_some("s1"), "latest_report":null}),
        );
        threads.push(
            json!({"id":format!("th-{id}"),"target":{"kind":"task","id":id},
            "session":session,"hold_seconds":if id=="wb-held" {30} else {0}}),
        );
        work.push(json!({"task":id,"undecided":id=="wb-undecided"}));
    }
    let mut view = json!({
        "journal":{"tasks":tasks}, "threads":threads, "goals":[{"mission":"m1","work":work}],
        "sessions":[{"id":"someone"},{"id":"main-1"}],
        "questions":[{"current":true,"answer":null,"thread":"th-wb-asked",
                      "affects":[{"kind":"task","id":"wb-affected"}]}],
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
}

#[test]
fn restart_limit_resets_after_each_rejection_and_generation() {
    let store = tempfile::tempdir().unwrap();
    let task = |generation, assessment: Option<&str>, report: Option<&str>| {
        json!({
            "id":"task",
            "state":{"phase":"ready","generation":generation},
            "latest_report":report,
            "assessments":assessment.map(|id| vec![json!({"id":id})]).unwrap_or_default()
        })
    };
    let reserve =
        |basis: &str| resume::reserve(store.path(), "task", basis, "seat", 3, &json!([])).unwrap();

    let initial = restart_basis(&task(2, None, Some("report-a")));
    assert!(reserve(&initial).is_some());
    assert!(reserve(&initial).is_some());
    assert!(
        reserve(&initial).is_none(),
        "a basis is capped after two starts"
    );
    assert!(
        resume::exhausted(store.path(), "seat")
            .unwrap()
            .iter()
            .any(|row| row.0 == "task")
    );
    let db = Connection::open_in_memory().unwrap();
    db.execute("CREATE TABLE tasks(id TEXT,document TEXT)", [])
        .unwrap();
    db.execute(
        "INSERT INTO tasks VALUES('task',?1)",
        [task(2, None, Some("report-a")).to_string()],
    )
    .unwrap();
    let visible = backoff::visible_restart_limits(store.path(), &db, "seat").unwrap();
    assert_eq!(visible.len(), 1);
    set_reason(store.path(), "slots_full");
    let shown = read_state(store.path(), "reason").unwrap();
    assert!(
        shown.starts_with("slots_full; restart_limit: task"),
        "{shown}"
    );

    let mut rejected = initial;
    for (assessment, generation) in [("assess-1", 2), ("assess-2", 2), ("assess-3", 2)] {
        let basis = restart_basis(&task(generation, Some(assessment), None));
        assert_ne!(basis, rejected);
        assert!(
            reserve(&basis).is_some(),
            "each rejection permits a restart"
        );
        assert!(
            !resume::exhausted(store.path(), "seat")
                .unwrap()
                .iter()
                .any(|row| row.0 == "task")
        );
        assert!(reserve(&basis).is_some());
        assert!(reserve(&basis).is_none());
        rejected = basis;
    }
    let next_generation = restart_basis(&task(3, Some("assess-3"), None));
    assert_ne!(next_generation, rejected);
    assert!(
        reserve(&next_generation).is_some(),
        "a new generation permits a restart"
    );
}

#[test]
fn restart_limit_reason_names_the_task_and_wait() {
    let reason = restart_limit_reason("ws-main", "generation:3|report:|assessment:assess-1");
    assert!(reason.starts_with("restart_limit: ws-main "));
    assert!(reason.contains("two starts"));
    assert!(reason.contains("new assessment or generation"));
    let combined = with_restart_limits(
        "starting ws-other".to_owned(),
        &[
            restart_limit_reason("agy", "generation:2|report:|assessment:a1"),
            restart_limit_reason("wake", "generation:2|report:|assessment:a2"),
        ],
    );
    assert!(combined.contains("starting ws-other"));
    assert!(combined.contains("restart_limit: agy"));
    assert!(combined.contains("restart_limit: wake"));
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
fn visible_screen_work_sorts_before_backend_work_with_task_id_tiebreak() {
    let tasks = vec![
        json!({"id":"a-backend","state":{"phase":"ready","generation":1},"mission":"m1",
            "revisions":[{"title":"Queue cleanup","requirements":"Remove stale rows"}],"latest_report":null}),
        json!({"id":"z-screen","state":{"phase":"ready","generation":1},"mission":"m1",
            "revisions":[{"title":"Screen change","requirements":"Fix the board page on web/screen"}],"latest_report":null}),
        json!({"id":"m-build","state":{"phase":"ready","generation":1},"mission":"m1",
            "revisions":[{"title":"Build guide","requirements":"Update build and require text"}],"latest_report":null}),
    ];
    let threads: Vec<_> = tasks
        .iter()
        .map(|t| {
            json!({"id":format!("th-{}", t["id"].as_str().unwrap()),
        "target":{"kind":"task","id":t["id"]}, "session":null, "hold_seconds":0})
        })
        .collect();
    let work: Vec<_> = tasks
        .iter()
        .map(|t| json!({"task":t["id"],"undecided":false}))
        .collect();
    let view = json!({"journal":{"tasks":tasks},"threads":threads,"goals":[{"mission":"m1","work":work}],
        "sessions":[],"questions":[]});
    assert_eq!(
        candidates(&view, "main"),
        vec!["z-screen", "a-backend", "m-build"]
    );
}
