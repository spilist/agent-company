use super::*;

#[test]
fn paired_observation_must_disprove_the_regression_before_recovery() {
    let mut failures = Vec::new();
    for replay in [false, true] {
        for (case, previous, current, median, reproduced, want_recovery) in [
            ("disagrees", 10_000_u64, 20_000_u64, Some(2.0), true, false),
            ("unavailable", 500, 1000, None, false, false),
            ("unchanged", 10_000, 12_000, Some(1.2), false, false),
            ("faster", 20_000, 10_000, Some(0.5), false, true),
        ] {
            let dir = tempfile::tempdir().unwrap();
            let root = dir.path();
            fs::create_dir_all(root.join("runtime/current")).unwrap();
            fs::write(root.join("runtime/current/revision"), "test-build").unwrap();
            valid_origins(root, &["valid"]);
            let append = |ms, transient, build| {
                append_with_validation(
                    root,
                    "test-build",
                    ms,
                    Some("valid"),
                    false,
                    transient,
                    Some(build),
                )
                .unwrap();
            };
            append(300., false, timing::Build::fixture(false));
            append(850., false, timing::Build::fixture(true));
            let before = read_rows(&series_file(root)).unwrap();
            assert!(
                before
                    .last()
                    .unwrap()
                    .state
                    .as_ref()
                    .unwrap()
                    .active
                    .is_some()
            );
            let mut sample = timing::Build::fixture(false);
            let pair = json!({"previous_us":previous,"current_us":current});
            sample.confirmation = Some(
                serde_json::from_value(json!({
                    "pairs":[pair,pair,pair],"fastest_ratio":median,"reproduced":reproduced
                }))
                .unwrap(),
            );
            append(300., replay, sample);
            let data = read_rows(&series_file(root)).unwrap();
            let mut state = data.last().unwrap().state.clone().unwrap();
            if replay {
                assert_eq!(state.retries.len(), 1);
                state.retry_validation(root).unwrap();
                assert_eq!(state.retries.len(), 0);
            }
            let recovered = state.pending.iter().any(|e| e.recovered);
            let active = state.active.is_some();
            if recovered != want_recovery || active == want_recovery {
                failures.push((case, replay));
            }
        }
    }
    assert!(failures.is_empty(), "{failures:?}");
}

#[test]
fn newer_adverse_sample_supersedes_queued_recovery() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join("runtime/current")).unwrap();
    fs::write(root.join("runtime/current/revision"), "same").unwrap();
    valid_origins(root, &["valid"]);
    for (ms, build) in [
        (300., timing::Build::fixture(false)),
        (850., timing::Build::fixture(true)),
        (300., timing::Build::paired(2_000_000, 1_000_000)),
    ] {
        append_with_validation(root, "same", ms, Some("valid"), false, false, Some(build)).unwrap();
    }
    let rows = read_rows(&series_file(root)).unwrap();
    let recovery = rows
        .last()
        .unwrap()
        .state
        .as_ref()
        .unwrap()
        .pending
        .last()
        .unwrap()
        .clone();
    assert!(recovery.recovered);
    append_with_validation(
        root,
        "same",
        850.,
        Some("valid"),
        false,
        false,
        Some(timing::Build::fixture(true)),
    )
    .unwrap();
    let rows = read_rows(&series_file(root)).unwrap();
    let state = rows.last().unwrap().state.as_ref().unwrap();
    assert!(state.active.is_some());
    assert!(!state.pending.iter().any(|event| event.id == recovery.id));
    assert!(
        !super::super::recovery::recovery_current(
            &storage::read_database(&root.join("journal.sqlite3")).unwrap(),
            root,
            &recovery.close_key(),
            &format!("ws-{PREFIX}{}", recovery.baseline.id)
        )
        .unwrap()
    );
}

#[test]
fn newer_unknown_sample_supersedes_recovery_created_by_retry_replay() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join("runtime/current")).unwrap();
    fs::write(root.join("runtime/current/revision"), "same").unwrap();
    valid_origins(root, &["valid"]);
    for (ms, transient, build) in [
        (300., false, timing::Build::fixture(false)),
        (850., false, timing::Build::fixture(true)),
        (300., true, timing::Build::paired(2_000_000, 1_000_000)),
    ] {
        append_with_validation(
            root,
            "same",
            ms,
            Some("valid"),
            false,
            transient,
            Some(build),
        )
        .unwrap();
    }
    let mut unknown = timing::Build::fixture(false);
    unknown.confirmation = None;
    append_with_validation(
        root,
        "same",
        850.,
        Some("valid"),
        false,
        false,
        Some(unknown),
    )
    .unwrap();
    let rows = read_rows(&series_file(root)).unwrap();
    let state = rows.last().unwrap().state.as_ref().unwrap();
    assert!(state.active.is_some());
    assert!(!state.pending.iter().any(|event| event.recovered));
}

#[test]
fn unreadable_receipts_pause_recovery_and_retain_the_new_sample() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join("runtime/current")).unwrap();
    fs::write(root.join("runtime/current/revision"), "same").unwrap();
    valid_origins(root, &["valid"]);
    for (ms, build) in [
        (300., timing::Build::fixture(false)),
        (850., timing::Build::fixture(true)),
        (300., timing::Build::paired(2_000_000, 1_000_000)),
    ] {
        append_with_validation(root, "same", ms, Some("valid"), false, false, Some(build)).unwrap();
    }
    fs::remove_file(root.join("journal.sqlite3")).unwrap();
    append_with_validation(
        root,
        "same",
        850.,
        Some("valid"),
        false,
        false,
        Some(timing::Build::fixture(true)),
    )
    .unwrap();
    let rows = read_rows(&series_file(root)).unwrap();
    let state = rows.last().unwrap().state.as_ref().unwrap();
    assert!(state.paused);
    assert_eq!(state.retries.len(), 1);
    assert!(head(&rows).is_none());
    valid_origins(root, &["valid"]);
    tick(root, "unused", &mut None).unwrap();
    let rows = read_rows(&series_file(root)).unwrap();
    let state = rows.last().unwrap().state.as_ref().unwrap();
    assert!(state.retries.is_empty());
    assert!(state.active.is_some());
    assert!(!state.pending.iter().any(|event| event.recovered));
}

#[test]
fn an_incident_that_main_closed_leaves_the_board_before_the_next_sample() {
    for phase in ["cancelled", "accepted"] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::create_dir_all(root.join("runtime/current")).unwrap();
        fs::write(root.join("runtime/current/revision"), "same").unwrap();
        valid_origins(root, &["valid"]);
        let add = |ms, slower| {
            let build = Some(timing::Build::fixture(slower));
            append_with_validation(root, "same", ms, Some("valid"), false, false, build).unwrap();
        };
        add(300., false);
        add(850., true);
        assert_eq!(status(root).level, Level::Attention);
        let rows = read_rows(&series_file(root)).unwrap();
        let task = format!("ws-{PREFIX}{}", rows.last().unwrap().id);
        let db = rusqlite::Connection::open(root.join("journal.sqlite3")).unwrap();
        db.execute_batch("ALTER TABLE tasks ADD COLUMN document TEXT")
            .unwrap();
        let set = |phase: &str| {
            let state = json!({"state":{"phase":phase}}).to_string();
            db.execute("DELETE FROM tasks WHERE id=?1", [&task])
                .unwrap();
            db.execute(
                "INSERT INTO tasks(id,document) VALUES(?1,?2)",
                [&task, &state],
            )
            .unwrap();
        };
        set("running");
        assert_eq!(status(root).level, Level::Attention);
        set(phase);
        let closed = status(root);
        assert_eq!(closed.level, Level::Ok, "{phase}: {}", closed.summary);
        add(850., false);
        let next = status(root);
        assert_eq!(next.level, Level::Ok, "{phase}: {}", next.summary);
    }
}

fn closes(root: &Path, id: &str, task: &str) -> bool {
    let db = storage::read_database(&root.join("journal.sqlite3")).unwrap();
    super::super::recovery::recovery_current(&db, root, &format!("perf-close-{id}"), task).unwrap()
}

#[test]
fn a_recovery_closes_only_an_untouched_task_for_the_measured_installed_release() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let revision = root.join("runtime/current/revision");
    fs::create_dir_all(root.join("runtime/current")).unwrap();
    fs::write(&revision, "same").unwrap();
    valid_origins(root, &["valid"]);
    for (ms, build) in [
        (300., timing::Build::fixture(false)),
        (850., timing::Build::fixture(true)),
        (300., timing::Build::paired(2_000_000, 1_000_000)),
    ] {
        append_with_validation(root, "same", ms, Some("valid"), false, false, Some(build)).unwrap();
    }
    let rows = read_rows(&series_file(root)).unwrap();
    let event = rows.last().unwrap().state.as_ref().unwrap().pending[1].clone();
    let mut last = rows.last().unwrap().clone();
    last.state.as_mut().unwrap().pending.remove(0);
    write_rows_atomic(&series_file(root), &[last]).unwrap();
    let task = format!("ws-{PREFIX}{}", event.baseline.id);
    let db = rusqlite::Connection::open(root.join("journal.sqlite3")).unwrap();
    db.execute_batch("ALTER TABLE tasks ADD COLUMN document TEXT")
        .unwrap();
    db.execute("INSERT INTO tasks(id) VALUES(?1)", [&task])
        .unwrap();
    let set = |phase: &str, sorties| {
        let document = json!({"state":{"phase":phase},"sorties":sorties}).to_string();
        db.execute(
            "UPDATE tasks SET document=?2 WHERE id=?1",
            [&task, &document],
        )
        .unwrap();
    };
    set("ready", json!([]));
    assert!(closes(root, &event.id, &task));
    set("running", json!([]));
    assert!(!closes(root, &event.id, &task), "taken");
    set("ready", json!([{"id":"earlier"}]));
    assert!(!closes(root, &event.id, &task), "taken before");
    set("ready", json!([]));
    fs::write(&revision, "newer").unwrap();
    assert!(!closes(root, &event.id, &task), "another release");
    fs::write(&revision, "same").unwrap();
    for (attempt, want) in [("another", false), (event.id.as_str(), true)] {
        let pending = json!({"rev":"same","at":1,"id":attempt}).to_string();
        fs::write(pending_file(root), pending).unwrap();
        assert_eq!(closes(root, &event.id, &task), want, "unmeasured {attempt}");
    }
    fs::write(pending_file(root), "{").unwrap();
    assert!(!closes(root, &event.id, &task), "unreadable attempt");
}

#[test]
fn an_unpaired_stored_recovery_reopens_its_incident_until_a_paired_one_closes_it() {
    for (case, ms, build, newer, want_active, want_recovered) in [
        ("quiet", 300., Some(false), false, Some("stored"), false),
        ("slow", 1100., Some(true), false, Some("stored"), false),
        ("paired", 300., None, false, None, true),
        ("newer", 300., Some(false), true, Some("later"), false),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        valid_origins(root, &["valid"]);
        fs::create_dir_all(root.join("runtime/current")).unwrap();
        fs::write(root.join("runtime/current/revision"), "same").unwrap();
        fs::create_dir_all(root.join("evidence")).unwrap();
        let base = |id| {
            json!({"id":id,"origin":"valid","rev":"older",
            "ms":300.0,"at":now_secs(),"median":false,"opened_by_median":false})
        };
        let row = json!({"rev":"same","id":"recovery","ms":310.0,"at":now_secs(),"state":{
            "active":newer.then(|| base("later")),"deferred":base("deferred"),
            "pending":[{"id":"recovery","rev":"same","at":now_secs(),"ms":310.0,
                "recovered":true,"baseline":base("stored")}]}});
        fs::write(series_file(root), format!("{row}\n")).unwrap();
        let task = format!("ws-{PREFIX}stored");
        assert!(!closes(root, "recovery", &task));
        let build = build.map_or_else(
            || timing::Build::paired(2_000_000, 1_000_000),
            timing::Build::fixture,
        );
        append_with_validation(root, "same", ms, Some("valid"), false, false, Some(build)).unwrap();
        let rows = read_rows(&series_file(root)).unwrap();
        let state = rows.last().unwrap().state.as_ref().unwrap();
        let active = state.active.as_ref().map(|base| base.id.as_str());
        assert_eq!(active, want_active, "{case}");
        assert!(!state.pending[0].recovered && state.pending[0].unproven);
        let recovered = state.pending.iter().any(|event| event.recovered);
        assert_eq!(recovered, want_recovered, "{case}");
        assert_eq!(state.deferred.is_some(), newer, "{case}");
    }
}
