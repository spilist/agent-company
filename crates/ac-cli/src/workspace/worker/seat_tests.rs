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

#[test]
fn a_task_sent_back_by_a_verdict_is_started_again_after_every_rejection() {
    use serde_json::json;
    let store = tempfile::tempdir().unwrap();
    let sessions = json!([]);
    let mut seen = std::collections::BTreeSet::new();
    for round in 0..4 {
        let assessments: Vec<_> = (0..round)
            .map(|n| json!({"id": format!("verdict-{n}")}))
            .collect();
        let task =
            json!({"latest_report": null, "assessments": assessments, "state": {"revision": 1}});
        let basis = crate::workspace::worker::seat_policy::attempt_basis(&task);
        let basis = basis.as_str();
        for _ in 0..2 {
            let name = crate::workspace::worker::resume::reserve(
                store.path(),
                "t",
                basis,
                "seat",
                1,
                &sessions,
            )
            .unwrap()
            .expect("a new verdict reopens the restart allowance");
            assert!(seen.insert(name), "names are never reused");
        }
        assert!(
            crate::workspace::worker::resume::reserve(
                store.path(),
                "t",
                basis,
                "seat",
                1,
                &sessions
            )
            .unwrap()
            .is_none(),
            "two attempts per verdict stay bounded"
        );
    }
}

#[test]
fn a_revision_after_a_verdict_reopens_the_restart_allowance() {
    use serde_json::json;
    let at = |revision| {
        crate::workspace::worker::seat_policy::attempt_basis(
            &json!({"latest_report": null, "assessments": [{"id": "v"}], "state": {"revision": revision}}),
        )
    };
    assert_ne!(at(1), at(2));
    assert_eq!(at(2), at(2));
}
