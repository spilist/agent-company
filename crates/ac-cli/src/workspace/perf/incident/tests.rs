use super::*;

fn valid_origins(root: &Path, ids: &[&str]) {
    let db = rusqlite::Connection::open(root.join("journal.sqlite3")).unwrap();
    db.execute_batch("CREATE TABLE workspace_requests(key TEXT); CREATE TABLE tasks(id TEXT); CREATE TABLE workspace_threads(id TEXT, target TEXT);").unwrap();
    for id in ids {
        db.execute("INSERT INTO tasks VALUES (?1)", [id]).unwrap();
        db.execute(
            "INSERT INTO workspace_threads VALUES (?1, ?2)",
            [*id, &json!({"kind":"task","id":id}).to_string()],
        )
        .unwrap();
    }
}

#[test]
fn transient_validation_failure_does_not_pause_pending_work() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join("runtime/current")).unwrap();
    fs::write(root.join("runtime/current/revision"), "same").unwrap();
    append(root, "same", 300., Some("valid")).unwrap();
    append(root, "same", 850., Some("valid")).unwrap();
    let before = read_rows(&series_file(root)).unwrap();
    let event = head(&before).unwrap().id.clone();
    append_with_validation(
        root,
        "same",
        850.,
        Some("valid"),
        true,
        true,
        Some(timing::Build::fixture(true)),
    )
    .unwrap();
    let after = read_rows(&series_file(root)).unwrap();
    assert_eq!(head(&after).unwrap().id, event);
    assert!(!after.last().unwrap().state.as_ref().unwrap().paused);
}

#[test]
fn unreadable_active_opening_is_checked_before_replaying_the_correction() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join("runtime/current")).unwrap();
    fs::write(root.join("runtime/current/revision"), "same").unwrap();
    append(root, "same", 300., None).unwrap();
    append(root, "same", 850., Some("legacy")).unwrap();
    // The configured origin was checked, but the receipt database is now unavailable.
    append(root, "same", 850., Some("corrected")).unwrap();
    let rows = read_rows(&series_file(root)).unwrap();
    let last = rows.last().unwrap();
    let state = last.state.as_ref().unwrap();
    assert_eq!(state.pending.len(), 1);
    assert_eq!(state.retries.len(), 1);
    valid_origins(root, &["corrected"]);
    tick(root, "unused", &mut None).unwrap();
    let replayed = read_rows(&series_file(root)).unwrap();
    let opening = head(&replayed).unwrap();
    assert_eq!(opening.id, last.id);
    assert_eq!(opening.baseline.id, last.id);
    assert_eq!(opening.baseline.origin.as_deref(), Some("corrected"));
}

#[test]
fn confirmed_phase_specific_cpu_regression_opens_with_its_phase() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join("runtime/current")).unwrap();
    fs::write(root.join("runtime/current/revision"), "same").unwrap();
    append_with_validation(
        root,
        "same",
        300.,
        Some("valid"),
        false,
        false,
        Some(timing::Build::fixture_profile(false)),
    )
    .unwrap();
    append_with_validation(
        root,
        "same",
        850.,
        Some("valid"),
        false,
        false,
        Some(timing::Build::fixture_profile(true)),
    )
    .unwrap();
    let rows = read_rows(&series_file(root)).unwrap();
    let event = head(&rows).unwrap();
    assert!(!event.recovered);
    assert!(
        event.diagnosis.contains("specific phase Wiki"),
        "{}",
        event.diagnosis
    );
}

#[test]
fn retries_preserve_sample_order_after_database_recovery() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join("runtime/current")).unwrap();
    fs::write(root.join("runtime/current/revision"), "same").unwrap();
    append(root, "same", 300., None).unwrap();
    append_with_validation(
        root,
        "same",
        850.,
        Some("valid"),
        true,
        true,
        Some(timing::Build::fixture(true)),
    )
    .unwrap();
    append(root, "same", 300., None).unwrap();
    valid_origins(root, &["valid"]);
    tick(root, "unused", &mut None).unwrap();
    let rows = read_rows(&series_file(root)).unwrap();
    let state = rows.last().unwrap().state.as_ref().unwrap();
    assert!(state.retries.is_empty());
    assert!(state.paused);
    assert!(state.active.is_none());
    assert_eq!(state.pending.len(), 2);
    assert!(state.pending[1].recovered);
}

#[test]
fn validation_backlog_is_bounded_and_overflow_is_visible() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join("evidence")).unwrap();
    let mut state = State::default();
    let mut row = Row {
        id: "sample".into(),
        state: None,
        local_ms: None,
        ci: None,
        build: None,
        rev: "same".into(),
        at: now_secs(),
        ms: 850.,
    };
    let limit = crate::workspace::duty::generated::sample_limit() as usize;
    for index in 0..(limit + 10) {
        let origin = if index % 2 == 0 { Some("valid") } else { None };
        state.record(origin, None, &row, true, false, index == 0);
    }
    assert_eq!(state.retries.len(), limit);
    assert!(state.retry_overflowed());
    let first = state.overflow_first.clone();
    state.record(Some("valid"), None, &row, true, true, true);
    assert_eq!(state.overflow_first, first);
    valid_origins(root, &["valid"]);
    state.retry_validation(root).unwrap();
    assert!(!state.paused);
    assert!(state.retries.is_empty());
    state.record(Some("missing"), None, &row, true, true, true);
    state.retry_validation(root).unwrap();
    assert!(state.paused);
    let pending_before = state.pending.len();
    state.record(Some("valid"), Some(&row), &row, true, false, false);
    assert_eq!(state.pending.len(), pending_before);
    row.state = Some(state);
    write_rows_atomic(&series_file(root), &[row]).unwrap();
    let status = status(root);
    assert_eq!(status.level, Level::Unknown);
    assert!(status.summary.contains("backlog overflow"));
}

#[test]
fn origin_requires_its_own_task_conversation() {
    let db = rusqlite::Connection::open_in_memory().unwrap();
    db.execute_batch("CREATE TABLE tasks(id TEXT); CREATE TABLE workspace_threads(id TEXT, target TEXT); INSERT INTO tasks VALUES ('task-a');").unwrap();
    assert!(!valid_origin(&db, "task-a").unwrap());
    db.execute(
        "INSERT INTO workspace_threads VALUES (?1, ?2)",
        ["task-a", r#"{"kind":"task","id":"task-b"}"#],
    )
    .unwrap();
    assert!(!valid_origin(&db, "task-a").unwrap());
    db.execute(
        "UPDATE workspace_threads SET target=?1",
        [r#"{"kind":"task","id":"task-a"}"#],
    )
    .unwrap();
    assert!(valid_origin(&db, "task-a").unwrap());
    db.execute_batch("DROP TABLE workspace_threads").unwrap();
    assert!(valid_origin(&db, "task-a").is_err());
}

#[test]
fn corrected_origin_retains_slowdown_after_invalid_measurement() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join("runtime/current")).unwrap();
    fs::write(root.join("runtime/current/revision"), "same").unwrap();
    append(root, "same", 300., None).unwrap();
    append_with_validation(
        root,
        "same",
        850.,
        None,
        true,
        false,
        Some(timing::Build::fixture(true)),
    )
    .unwrap();
    append(root, "same", 850., Some("valid")).unwrap();
    let rows = read_rows(&series_file(root)).unwrap();
    assert_eq!(
        rows.last().unwrap().state.as_ref().unwrap().pending.len(),
        1
    );
}

#[test]
fn unset_origin_keeps_measurements_and_pauses_the_queue() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    valid_origins(root, &["first", "second"]);
    fs::create_dir_all(root.join("runtime/current")).unwrap();
    fs::write(root.join("runtime/current/revision"), "same").unwrap();
    let rows = || read_rows(&series_file(root)).unwrap();
    for ms in [300., 600., 1200.] {
        append(root, "same", ms, None).unwrap();
    }
    assert_eq!(status(root).level, Level::Attention);
    assert!(
        rows()
            .last()
            .unwrap()
            .state
            .as_ref()
            .unwrap()
            .pending
            .is_empty()
    );
    append(root, "same", 3000., Some("first")).unwrap();
    append(root, "same", 4000., None).unwrap();
    tick(root, "unused", &mut None).unwrap();
    assert!(head(&rows()).is_none());
    append(root, "same", 1200., None).unwrap();
    let paused = rows();
    assert!(head(&paused).is_none());
    let sample = paused.last().unwrap();
    let queued = &sample.state.as_ref().unwrap().pending;
    assert_eq!(queued.len(), 2);
    assert!(queued[1].recovered);

    append(root, "same", 3000., Some("second")).unwrap();
    let series = rows();
    let latest = series.last().unwrap();
    let state = latest.state.as_ref().unwrap();
    let [first, recovery, second] = state.pending.as_slice() else {
        panic!("unexpected incident queue: {:?}", state.pending);
    };
    assert_eq!(head(&series).unwrap().id, queued[0].id);
    assert_eq!(first.baseline.origin.as_deref(), Some("first"));
    assert_eq!(first.baseline.id, first.id);
    assert!(!first.recovered);
    assert_eq!(recovery.id, sample.id);
    assert_ne!(recovery.id, first.id);
    assert!(recovery.recovered);
    assert_eq!(recovery.baseline.id, first.id);
    assert_eq!(recovery.baseline.origin.as_deref(), Some("first"));
    assert_ne!(second.id, first.id);
    assert_eq!(second.id, latest.id);
    assert_eq!(second.baseline.id, second.id);
    assert_eq!(second.baseline.origin.as_deref(), Some("second"));
    assert!(!second.recovered);
    let active = state.active.as_ref().unwrap();
    assert_eq!(active.id, second.id);
    assert_eq!(active.origin.as_deref(), Some("second"));
}

#[test]
fn pruning_and_a_pending_retry_keep_the_first_incident_and_its_baseline() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    valid_origins(root, &["ws-first"]);
    fs::create_dir_all(root.join("runtime/current")).unwrap();
    fs::write(root.join("runtime/current/revision"), "same").unwrap();
    let file = series_file(root);
    append(root, "same", 640.0, Some("ws-first")).unwrap();
    mark_pending(root, "same").unwrap();
    let pending = fs::read(pending_file(root)).unwrap();
    append(root, "same", 7700.0, Some("ws-first")).unwrap();
    // The rename succeeded but cleanup did not.
    fs::write(pending_file(root), pending).unwrap();
    assert_eq!(status(root).level, Level::Attention);
    append(root, "same", 7700.0, Some("ws-first")).unwrap();
    let mut rows = read_rows(&file).unwrap();
    assert_eq!(rows.len(), 2);
    let incident = rows[1].id.clone();
    for row in &mut rows {
        row.at -= MAX_AGE_SECS + 1;
    }
    write_rows_atomic(&file, &rows).unwrap();
    let before = fs::read(&file).unwrap();
    assert_eq!(status(root).level, Level::Unknown);
    assert_eq!(fs::read(&file).unwrap(), before);
    mark_pending(root, "same").unwrap();
    assert_eq!(status(root).level, Level::Unknown);
    append(root, "same", 7700.0, Some("ws-first")).unwrap();
    append(root, "same", 640.0, Some("ws-first")).unwrap();
    append(root, "same", 7700.0, Some("ws-first")).unwrap();
    let rows = read_rows(&file).unwrap();
    assert_eq!(rows.len(), 3);
    let state = rows.last().unwrap().state.as_ref().unwrap();
    assert_eq!(state.pending.len(), 4);
    for (index, event) in state.pending[..3].iter().enumerate() {
        assert_eq!(event.baseline.id, incident);
        assert_eq!(event.recovered, index == 2);
    }
    assert_ne!(state.active.as_ref().unwrap().id, incident);
}

#[test]
fn persisting_slowdown_without_a_pair_reproduction_does_not_recover_the_incident() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join("runtime/current")).unwrap();
    fs::write(root.join("runtime/current/revision"), "same").unwrap();
    valid_origins(root, &["valid"]);
    for (ms, regressed) in [(300., false), (850., true), (850., false), (300., false)] {
        let build = Some(timing::Build::fixture_profile(regressed));
        append_with_validation(root, "same", ms, Some("valid"), false, false, build).unwrap();
        let rows = read_rows(&series_file(root)).unwrap();
        let state = rows.last().unwrap().state.as_ref().unwrap();
        assert_eq!(
            (
                state.active.is_none(),
                state.pending.last().is_some_and(|e| e.recovered)
            ),
            (ms == 300., ms == 300. && state.pending.len() > 1),
            "{ms} {regressed}"
        );
    }
}

#[test]
fn paired_observation_must_disprove_the_regression_before_recovery() {
    let mut failures = Vec::new();
    for replay in [false, true] {
        for (case, previous, current, median, reproduced, want_recovery) in [
            ("disagrees", 10_000_u64, 20_000_u64, Some(2.0), true, false),
            ("unavailable", 500, 1000, None, false, false),
            ("valid", 10_000, 12_000, Some(1.2), false, true),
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
                    "pairs":[pair,pair,pair],"median_ratio":median,"reproduced":reproduced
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
            eprintln!(
                "OBSERVATION case={case} replay={replay} recovered={recovered} active={active}"
            );
            if recovered != want_recovery || active == want_recovery {
                failures.push((case, replay));
            }
        }
    }
    assert!(failures.is_empty(), "{failures:?}");
}
