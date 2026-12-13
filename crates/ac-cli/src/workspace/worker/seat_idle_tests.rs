use super::*;
use serde_json::json;

fn store() -> (tempfile::TempDir, Connection) {
    let dir = tempfile::tempdir().unwrap();
    crate::workspace::store::initialize(dir.path()).unwrap();
    let db = Connection::open(dir.path().join("journal.sqlite3")).unwrap();
    db.execute("INSERT INTO missions(id,document) VALUES('m1','{}')", [])
        .unwrap();
    (dir, db)
}

fn task(db: &Connection, id: &str, phase: &str, sortie: Option<&str>) {
    let document = json!({"id":id,"mission":"m1","state":{"phase":phase,"revision":1,"generation":1},
        "current_sortie":sortie,"latest_report":null,"reference":null,
        "revisions":[],"sorties":[],"reports":[],"assessments":[]});
    db.execute(
        "INSERT INTO tasks(id,mission,document) VALUES(?1,'m1',?2)",
        rusqlite::params![id, document.to_string()],
    )
    .unwrap();
}

fn thread(db: &Connection, id: &str, target: &str) {
    db.execute(
        "INSERT INTO workspace_threads(id,target_key,target,revision,generation,session) VALUES(?1,?2,?3,1,1,NULL)",
        rusqlite::params![id, format!("task:{target}"), json!({"kind":"task","id":target}).to_string()],
    )
    .unwrap();
}

fn hold(db: &Connection, thread: &str) {
    db.execute(
        "INSERT INTO workspace_holds(thread,seconds,document) VALUES(?1,60,'{}')",
        [thread],
    )
    .unwrap();
}

#[test]
fn an_idle_tick_counts_ready_work_by_what_keeps_it() {
    let (dir, db) = store();
    let read = || crate::storage::read_database(&dir.path().join("journal.sqlite3")).unwrap();
    assert_eq!(idle(&read()), Some(Idle::NoReady), "an empty journal");

    task(&db, "running", "running", Some("s1"));
    task(&db, "accepted", "accepted", Some("s2"));
    assert_eq!(idle(&read()), Some(Idle::NoReady), "nothing ready");

    task(&db, "held", "ready", None);
    hold(&db, "held");
    task(&db, "taken", "ready", Some("s3"));
    task(&db, "twice-held", "ready", None);
    thread(&db, "twice-held-2", "twice-held");
    hold(&db, "twice-held");
    hold(&db, "twice-held-2");
    task(&db, "unrouted", "ready", None);
    db.execute("DELETE FROM workspace_threads WHERE id='unrouted'", [])
        .unwrap();
    let blocked = Idle::Held {
        taken: 1,
        held: 2,
        unrouted: 1,
    };
    assert_eq!(idle(&read()), Some(blocked));
    assert_eq!(
        idle(&read()).unwrap().reason(),
        "ready_held: 4 ready (1 taken, 2 held, 1 without a conversation)"
    );
    assert_eq!(Idle::NoReady.reason(), "no_work");
}

#[test]
fn what_the_state_could_not_read_goes_to_the_state() {
    let (dir, db) = store();
    let read = || crate::storage::read_database(&dir.path().join("journal.sqlite3")).unwrap();
    task(&db, "held", "ready", None);
    hold(&db, "held");
    assert_eq!(
        idle(&read()),
        Some(Idle::Held {
            taken: 0,
            held: 1,
            unrouted: 0
        })
    );

    db.execute(
        "UPDATE tasks SET document=json_set(document,'$.state.phase','paused') WHERE id='held'",
        [],
    )
    .unwrap();
    assert_eq!(idle(&read()), None, "an unknown phase");
    db.execute(
        "UPDATE tasks SET document=json_set(document,'$.state.phase','ready') WHERE id='held'",
        [],
    )
    .unwrap();
    assert_eq!(
        idle(&read()),
        Some(Idle::Held {
            taken: 0,
            held: 1,
            unrouted: 0
        })
    );

    db.execute(
        "INSERT INTO workspace_threads(id,target_key,target,revision,generation,session) VALUES('odd','odd','{\"kind\":\"elsewhere\"}',1,1,NULL)",
        [],
    )
    .unwrap();
    assert_eq!(idle(&read()), None, "an unparsable target");
    db.execute("DELETE FROM workspace_threads WHERE id='odd'", [])
        .unwrap();

    db.execute_batch("PRAGMA user_version = 1").unwrap();
    assert_eq!(idle(&read()), None, "another schema");
}

fn run(root: &std::path::Path, key: &str, command: serde_json::Value) -> serde_json::Value {
    let request: crate::workspace::types::Request =
        serde_json::from_value(json!({"key": key, "actor": "commander", "command": command}))
            .unwrap();
    crate::workspace::store::apply(root, &request, "authenticated_workspace").unwrap()
}

/// The state route's selection over the sources its view takes tasks and threads from, in one
/// transaction, with every goal decided, no question and no route. `store::show` itself also reads
/// the host's repository file, which a unit test may not, so the process test covers the route.
fn state_candidates(root: &std::path::Path) -> Vec<String> {
    let mut db = crate::storage::read_database(&root.join("journal.sqlite3")).unwrap();
    let tx = db.transaction().unwrap();
    let journal = crate::journal::store::show_in(&tx, root, None).unwrap();
    let threads = crate::workspace::threads::all(&tx).unwrap();
    let goals: Vec<serde_json::Value> = journal
        .tasks
        .iter()
        .map(|t| json!({"mission": t.mission, "work": [{"task": t.id, "undecided": false}]}))
        .collect();
    let view = json!({"journal": {"tasks": journal.tasks}, "threads": threads, "questions": [],
        "sessions": [], "goals": goals});
    super::super::seat::candidates(&view, "main")
}

#[test]
fn the_shortcut_is_idle_only_where_the_state_route_selects_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    crate::workspace::store::initialize(root).unwrap();
    let read = || crate::storage::read_database(&root.join("journal.sqlite3")).unwrap();
    let agree = |label: &str| {
        let known = idle(&read());
        let chosen = state_candidates(root);
        assert!(
            known.is_none() || chosen.is_empty(),
            "{label}: idle {known:?} but the state selects {chosen:?}"
        );
        (known, chosen)
    };
    assert_eq!(agree("empty"), (Some(Idle::NoReady), vec![]));
    let opened = run(
        root,
        "open-1",
        json!({"operation":"open","title":"Work","body":"Take it.","requirements":"Reports.","consumer":"commander","session":null}),
    );
    let task = opened["result"]["object"].as_str().unwrap().to_owned();
    let (known, chosen) = agree("ready");
    assert_eq!(
        (known, chosen),
        (None, vec![task.clone()]),
        "the oracle selects"
    );
    run(
        root,
        "discuss-1",
        json!({"operation":"discuss","target":{"kind":"task","id":task},"body":"Another discussion","session":null}),
    );
    let threads: Vec<String> = read()
        .prepare("SELECT id FROM workspace_threads ORDER BY rowid")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap();
    assert_eq!(threads.len(), 2, "{threads:?}");
    let hold = |key: &str, thread: &str, seconds: u64| {
        run(
            root,
            key,
            json!({"operation":"hold","thread":thread,"seconds":seconds,"reason":"Wait for the gate"}),
        )
    };
    hold("hold-first", &threads[0], 600);
    assert_eq!(
        agree("first held"),
        (None, vec![]),
        "the second one is free"
    );
    hold("hold-second", &threads[1], 600);
    assert_eq!(
        agree("both held"),
        (
            Some(Idle::Held {
                taken: 0,
                held: 1,
                unrouted: 0
            }),
            vec![]
        )
    );
    hold("release-first", &threads[0], 0);
    assert_eq!(agree("first released"), (None, vec![task.clone()]));
}
