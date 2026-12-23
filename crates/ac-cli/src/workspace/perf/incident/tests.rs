use super::*;

fn valid_origins(root: &Path, ids: &[&str]) {
    let db = rusqlite::Connection::open(root.join("journal.sqlite3")).unwrap();
    db.execute_batch("CREATE TABLE workspace_requests(key TEXT); CREATE TABLE tasks(id TEXT, document TEXT); CREATE TABLE workspace_threads(id TEXT, target TEXT);").unwrap();
    for id in ids {
        db.execute("INSERT INTO tasks(id) VALUES (?1)", [id])
            .unwrap();
        db.execute(
            "INSERT INTO workspace_threads VALUES (?1, ?2)",
            [*id, &json!({"kind":"task","id":id}).to_string()],
        )
        .unwrap();
    }
}

fn unreadable_store() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir_all(dir.path().join("runtime/current")).unwrap();
    fs::create_dir_all(dir.path().join("evidence")).unwrap();
    fs::write(dir.path().join("runtime/current/revision"), "same").unwrap();
    dir
}

fn store(origins: &[&str]) -> tempfile::TempDir {
    let dir = unreadable_store();
    valid_origins(dir.path(), origins);
    dir
}

fn same() -> timing::Build {
    timing::Build::fixture(false)
}

fn slower() -> timing::Build {
    timing::Build::fixture(true)
}

fn unavailable() -> timing::Build {
    let mut build = same();
    build.confirmation = None;
    build
}

fn faster() -> timing::Build {
    timing::Build::paired(2_000_000, 1_000_000)
}

fn add(root: &Path, ms: f64, origin: Option<&str>, build: timing::Build) {
    append_with_validation(root, "same", ms, origin, false, false, Some(build)).unwrap();
}

fn add_transient(root: &Path, ms: f64, build: timing::Build) {
    append_with_validation(root, "same", ms, Some("valid"), true, true, Some(build)).unwrap();
}

fn last(root: &Path) -> Row {
    read_rows(&series_file(root)).unwrap().pop().unwrap()
}

fn state(root: &Path) -> State {
    last(root).state.unwrap()
}

fn row(id: &str, first_ms: Option<f64>, ms: f64, build: Option<timing::Build>) -> Row {
    Row {
        id: id.into(),
        state: None,
        local_ms: None,
        ci: None,
        build: build.map(|build| to_raw_value(&build).unwrap()),
        first_ms,
        rev: id.into(),
        at: now_secs(),
        ms,
    }
}

fn record_then_restart(state: &mut State, previous: Option<&Row>, current: &Row) {
    state.record(Some("origin"), previous, current, true, false, false);
    *state = serde_json::from_value(json!(state)).unwrap();
}

mod median;
mod paired;

#[test]
fn transient_validation_failure_does_not_pause_pending_work() {
    let dir = unreadable_store();
    let root = dir.path();
    add(root, 300., Some("valid"), slower());
    add(root, 850., Some("valid"), slower());
    let event = state(root).pending[0].id.clone();
    add_transient(root, 850., slower());
    let after = state(root);
    assert_eq!(after.pending[0].id, event);
    assert!(!after.paused);
}

#[test]
fn unreadable_active_opening_is_checked_before_replaying_the_correction() {
    let dir = unreadable_store();
    let root = dir.path();
    add(root, 300., None, same());
    add(root, 850., Some("legacy"), slower());
    // The configured origin was checked, but the receipt database is now unavailable.
    add(root, 850., Some("corrected"), slower());
    let latest = last(root);
    let before = latest.state.unwrap();
    assert_eq!((before.pending.len(), before.retries.len()), (1, 1));
    valid_origins(root, &["corrected"]);
    let mut idle = None;
    tick(root, "unused", &mut idle).unwrap();
    let opening = state(root).pending[0].clone();
    assert_eq!(opening.id, latest.id);
    assert_eq!(opening.baseline.id, latest.id);
    assert_eq!(opening.baseline.origin.as_deref(), Some("corrected"));
    let next = tick(root, "unused", &mut idle);
    assert!(next.is_err(), "the opening is still owed");
}

#[test]
fn confirmed_phase_specific_cpu_regression_opens_with_its_phase() {
    let dir = unreadable_store();
    let root = dir.path();
    for (ms, slow) in [(300., false), (850., true)] {
        let build = timing::Build::fixture_profile(slow);
        add(root, ms, Some("valid"), build);
    }
    let event = state(root).pending[0].clone();
    assert!(!event.recovered);
    let said = &event.diagnosis;
    assert!(said.contains("specific phase Wiki"), "{said}");
}

#[test]
fn retries_preserve_sample_order_after_database_recovery() {
    let dir = unreadable_store();
    let root = dir.path();
    add(root, 300., None, slower());
    add_transient(root, 850., slower());
    let mut pairs_without_verdict = json!(last(root));
    let retry = &mut pairs_without_verdict["state"]["retries"][0];
    retry["current"]["build"] = json!(slower());
    retry
        .as_object_mut()
        .unwrap()
        .retain(|key, _| key != "observation" && key != "improved");
    write_rows_atomic(
        &series_file(root),
        &[serde_json::from_value(pairs_without_verdict).unwrap()],
    )
    .unwrap();
    add(root, 300., None, faster());
    valid_origins(root, &["valid"]);
    tick(root, "unused", &mut None).unwrap();
    let state = state(root);
    assert!(state.retries.is_empty());
    assert!(state.paused);
    assert!(state.active.is_none());
    assert_eq!(state.pending.len(), 2);
    assert!(state.pending[1].recovered);
}

#[test]
fn validation_backlog_is_bounded_and_overflow_is_visible() {
    let dir = store(&["valid"]);
    let root = dir.path();
    let mut state = State::default();
    let mut row = row("same", None, 850., None);
    let limit = crate::workspace::duty::generated::sample_limit() as usize;
    let before = super::tests::row("before", None, 300., None);
    let slow = super::tests::row("retained", None, 850., Some(slower()));
    state.record(Some("valid"), Some(&before), &slow, true, false, true);
    for index in 0..(limit + 10) {
        let origin = if index % 2 == 0 { Some("valid") } else { None };
        state.record(origin, None, &row, true, false, index == 0);
    }
    assert_eq!(state.retries.len(), limit);
    assert!(state.retry_overflowed());
    let first = state.overflow_first.clone();
    state.record(Some("valid"), None, &row, true, true, true);
    assert_eq!(state.overflow_first, first);
    state.retry_validation(root).unwrap();
    assert!(!state.paused);
    assert!(state.retries.is_empty());
    state.record(Some("missing"), None, &row, true, true, true);
    state.retry_validation(root).unwrap();
    assert!(state.paused);
    state.record(None, None, &row, true, false, false);
    state.retry_validation(root).unwrap();
    assert!(state.paused);
    state.record(Some("valid"), None, &row, true, true, true);
    state.retry_validation(root).unwrap();
    assert!(!state.paused);
    let slowed = super::tests::row("slowed", None, 1700., Some(slower()));
    let pending_before = state.pending.len();
    record_then_restart(&mut state, Some(&row), &slowed);
    assert_eq!(state.pending.len(), pending_before);
    state.paused = true;
    row.state = Some(state);
    write_rows_atomic(&series_file(root), &[row]).unwrap();
    let status = status(root);
    assert_eq!(status.level, Level::Unknown);
    assert!(status.summary.contains("backlog overflow"));
    tick(root, "unused", &mut None).unwrap();
    let resumed = super::tests::state(root);
    assert!(
        !resumed.overflow_pending && !resumed.paused,
        "a frozen queue resumes without a retained sample"
    );
    let kept: Vec<_> = resumed.pending.iter().map(|e| e.id.as_str()).collect();
    assert_eq!(kept, ["retained"]);
    assert!(resumed.active.is_some());
}

#[test]
fn origin_requires_its_own_task_conversation() {
    let db = rusqlite::Connection::open_in_memory().unwrap();
    db.execute_batch("CREATE TABLE tasks(id TEXT); CREATE TABLE workspace_threads(id TEXT, target TEXT); INSERT INTO tasks VALUES ('task-a');").unwrap();
    assert!(!valid_origin(&db, "task-a").unwrap());
    db.execute_batch(
        r#"INSERT INTO workspace_threads VALUES ('task-a', '{"kind":"task","id":"task-b"}')"#,
    )
    .unwrap();
    assert!(!valid_origin(&db, "task-a").unwrap());
    db.execute_batch(r#"UPDATE workspace_threads SET target='{"kind":"task","id":"task-a"}'"#)
        .unwrap();
    assert!(valid_origin(&db, "task-a").unwrap());
    db.execute_batch("DROP TABLE workspace_threads").unwrap();
    assert!(valid_origin(&db, "task-a").is_err());
}

#[test]
fn corrected_origin_retains_slowdown_after_invalid_measurement() {
    let dir = unreadable_store();
    let root = dir.path();
    add(root, 300., None, slower());
    append_with_validation(root, "same", 850., None, true, false, Some(slower())).unwrap();
    add(root, 850., Some("valid"), slower());
    assert_eq!(state(root).pending.len(), 1);
}

#[test]
fn unset_origin_keeps_measurements_and_pauses_the_queue() {
    let dir = store(&["first", "second"]);
    let root = dir.path();
    let head_id = || head(&[last(root)]).map(|event| event.id.clone());
    for ms in [300., 600., 1200.] {
        add(root, ms, None, slower());
    }
    assert_eq!(status(root).level, Level::Attention);
    assert!(state(root).pending.is_empty());
    add(root, 3000., Some("first"), slower());
    add(root, 4000., None, slower());
    tick(root, "unused", &mut None).unwrap();
    assert!(head_id().is_none());
    add(root, 1200., None, faster());
    assert!(head_id().is_none());
    let queued = state(root).pending;
    assert_eq!(queued.len(), 2);
    assert!(queued[1].recovered);

    add(root, 3000., Some("second"), slower());
    let latest = last(root);
    let state = latest.state.unwrap();
    let [first, second] = state.pending.as_slice() else {
        panic!("unexpected incident queue: {:?}", state.pending);
    };
    assert_eq!(head_id().as_ref(), Some(&queued[0].id));
    let active = state.active.as_ref().unwrap();
    for base in [&first.baseline, &second.baseline, active] {
        assert_eq!(base.id, first.id);
        assert_eq!(base.origin.as_deref(), Some("first"));
    }
    assert!(!first.recovered && !second.recovered);
    assert_ne!(second.id, first.id);
    assert_eq!(second.id, latest.id);
}

#[test]
fn pruning_and_a_pending_retry_keep_the_first_incident_and_its_baseline() {
    let dir = store(&["ws-first"]);
    let root = dir.path();
    let file = series_file(root);
    let add = |ms, build| add(root, ms, Some("ws-first"), build);
    add(640., same());
    mark_pending(root, "same").unwrap();
    let pending = fs::read(pending_file(root)).unwrap();
    add(7700., slower());
    // The rename succeeded but cleanup did not.
    fs::write(pending_file(root), pending).unwrap();
    assert_eq!(status(root).level, Level::Attention);
    add(7700., slower());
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
    add(7700., slower());
    add(640., faster());
    add(7700., slower());
    let rows = read_rows(&file).unwrap();
    assert_eq!(rows.len(), 3);
    let state = state(root);
    assert_eq!(state.pending.len(), 3);
    for event in &state.pending {
        assert_eq!(event.baseline.id, incident);
        assert!(!event.recovered);
    }
    assert_eq!(state.active.as_ref().unwrap().id, incident);
}

#[test]
fn an_opening_without_a_valid_origin_is_retired_with_its_follow_ups_unless_it_was_sent() {
    let dir = store(&["valid"]);
    let root = dir.path();
    let mut last = row("last", Some(850.), 850., Some(slower()));
    let mut state = State::default();
    record_then_restart(
        &mut state,
        Some(&row("before", Some(300.), 300., None)),
        &last,
    );
    let mut dependent = state.pending[0].clone();
    dependent.id = "dependent".into();
    state.pending.push(dependent);
    for origin in [Some("missing"), None] {
        for event in &mut state.pending {
            event.baseline.origin = origin.map(str::to_owned);
        }
        let mut queued = state.clone();
        let mut later = queued.pending[0].clone();
        (later.id, later.baseline.id) = ("later".into(), "later".into());
        later.baseline.origin = Some("valid".into());
        queued.pending.push(later);
        last.state = Some(queued);
        write_rows_atomic(&series_file(root), &[last.clone()]).unwrap();
        let mut idle = None;
        tick(root, "unused", &mut idle).unwrap();
        let retired = super::tests::state(root);
        assert!(retired.active.is_none());
        let kept: Vec<_> = retired.pending.iter().map(|e| e.id.as_str()).collect();
        assert_eq!(kept, ["later"]);
        assert_eq!(retired.deferred.unwrap().rev, "before");
        let next = tick(root, "unused", &mut idle);
        assert!(next.is_err(), "the later opening is still owed");
    }
    let mut behind = last.clone();
    let queued = behind.state.as_mut().unwrap();
    queued.active = Some(queued.pending[2].baseline.clone());
    write_rows_atomic(&series_file(root), &[behind]).unwrap();
    tick(root, "unused", &mut None).unwrap();
    let kept = super::tests::state(root);
    assert_eq!(kept.active.unwrap().id, "later");
    assert_eq!(kept.pending.len(), 1);
    assert_eq!(kept.pending[0].id, "later");
    let mut queue = state.clone();
    let mut earlier = queue.pending[0].clone();
    (earlier.id, earlier.baseline.id) = ("earlier".into(), "earlier".into());
    earlier.baseline.origin = Some("valid".into());
    queue.pending.insert(0, earlier);
    queue.retry_validation(root).unwrap();
    assert!(queue.active.is_none());
    assert_eq!(queue.pending.len(), 1, "only the bad opening is retired");
    assert_eq!(queue.pending[0].id, "earlier");
    let db = rusqlite::Connection::open(root.join("journal.sqlite3")).unwrap();
    db.execute_batch("INSERT INTO workspace_requests VALUES('state-build-last')")
        .unwrap();
    write_rows_atomic(&series_file(root), &[last]).unwrap();
    tick(root, "unused", &mut None).unwrap();
    let sent = super::tests::state(root);
    assert_eq!(sent.pending[0].id, "dependent");
    assert!(sent.active.is_some());
}

mod recovery;
