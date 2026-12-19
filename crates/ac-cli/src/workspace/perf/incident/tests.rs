use super::*;
use serde_json::value::to_raw_value;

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
    append_with_validation(root, "same", 850., Some("valid"), true, true, None).unwrap();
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
fn retries_preserve_sample_order_after_database_recovery() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join("runtime/current")).unwrap();
    fs::write(root.join("runtime/current/revision"), "same").unwrap();
    append(root, "same", 300., None).unwrap();
    append_with_validation(root, "same", 850., Some("valid"), true, true, None).unwrap();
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
    append_with_validation(root, "same", 850., None, true, false, None).unwrap();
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

const PHASES: [&str; 5] = ["open", "journal", "conversations", "board", "history"];

fn row(id: &str, ms: f64, cpu_ms: [u64; 5]) -> Row {
    let cpu: serde_json::Map<String, serde_json::Value> = PHASES
        .iter()
        .zip(cpu_ms)
        .map(|(name, ms)| (name.to_string(), json!(ms * 1000)))
        .collect();
    Row {
        id: id.into(),
        state: None,
        local_ms: None,
        ci: None,
        build: Some(to_raw_value(&json!({"thread_cpu_us": cpu, "run_queue_us": 10500})).unwrap()),
        rev: id.into(),
        at: 0,
        ms,
    }
}

const CALM: [u64; 5] = [200, 600, 300, 400, 100];

fn feed(state: &mut State, samples: &[(f64, [u64; 5])]) {
    let mut previous = row("base", 1500.0, CALM);
    for (i, (ms, cpu)) in samples.iter().enumerate() {
        let current = row(&format!("s{i}"), *ms, *cpu);
        state.record(
            Some("origin"),
            Some(&previous),
            &current,
            true,
            false,
            false,
        );
        previous = current;
    }
}

#[test]
fn even_growth_is_contention_and_opens_nothing() {
    let mut state = State::default();
    feed(&mut state, &[(2500.0, [330, 990, 500, 660, 160])]);
    assert!(state.pending.is_empty() && state.active.is_none());
}

#[test]
fn one_phase_growth_opens_with_its_clue() {
    let mut state = State::default();
    feed(&mut state, &[(2500.0, [200, 1600, 300, 400, 100])]);
    let event = &state.pending[0];
    assert!(state.active.is_some() && !event.recovered);
    assert!(
        event
            .clue
            .as_deref()
            .unwrap()
            .starts_with("Thread CPU vs baseline, largest first: journal 2.67x")
    );
}

#[test]
fn persistent_contention_opens_on_the_third_slow_install() {
    let mut state = State::default();
    let slow = (2500.0, [330, 990, 500, 660, 160]);
    feed(&mut state, &[slow, slow]);
    assert!(state.active.is_none());
    feed(&mut state, &[slow]);
    assert!(state.active.is_some());
}

#[test]
fn rows_without_build_timings_keep_the_single_sample_rule() {
    let mut state = State::default();
    let (mut before, mut after) = (row("a", 1500.0, CALM), row("b", 2500.0, CALM));
    (before.build, after.build) = (None, None);
    state.record(Some("origin"), Some(&before), &after, true, false, false);
    assert!(state.active.is_some());
}

#[test]
fn recovery_after_noise_sets_the_close_event() {
    let mut state = State::default();
    feed(
        &mut state,
        &[(2500.0, [200, 1600, 300, 400, 100]), (1550.0, CALM)],
    );
    assert!(state.active.is_none());
    assert!(state.pending.last().unwrap().recovered);
}

#[test]
fn replayed_noise_episodes_were_five_slow_samples_and_now_open_nothing() {
    let noisy = [330, 990, 500, 660, 160];
    let (mut old_rule, mut new_rule) = (0, State::default());
    let mut opened = 0;
    for i in 0..5 {
        let calm = row("calm", 1584.0, CALM);
        let noise = row("noise", 2515.0, noisy);
        old_rule += usize::from(slow(ratio(noise.ms, calm.ms)));
        new_rule.record(Some("origin"), Some(&calm), &noise, true, false, false);
        opened += usize::from(new_rule.active.is_some());
        new_rule.record(
            Some("origin"),
            Some(&noise),
            &row(&format!("c{i}"), 1584.0, CALM),
            true,
            false,
            false,
        );
    }
    assert_eq!((old_rule, opened, new_rule.pending.len()), (5, 0, 0));
}

#[test]
fn contention_that_recovers_leaves_nothing_pinned() {
    let mut state = State::default();
    feed(
        &mut state,
        &[(2500.0, [330, 990, 500, 660, 160]), (1550.0, CALM)],
    );
    assert!(state.deferred.is_none() && state.slow_streak == 0);
}

#[test]
fn queue_wait_without_cpu_growth_is_contention_but_flat_wait_is_not() {
    let mut waited = row("w", 2500.0, CALM);
    waited.build = Some(
        to_raw_value(&json!({"thread_cpu_us": waited_cpu(), "run_queue_us": 900_000})).unwrap(),
    );
    let calm = row("c", 1500.0, CALM);
    assert!(shape::contention(Some(&calm), &waited));
    let mut unwaited = waited.clone();
    unwaited.build =
        Some(to_raw_value(&json!({"thread_cpu_us": waited_cpu(), "run_queue_us": 1000})).unwrap());
    assert!(!shape::contention(Some(&calm), &unwaited));
}

fn waited_cpu() -> serde_json::Value {
    let cpu: serde_json::Map<String, serde_json::Value> = PHASES
        .iter()
        .zip(CALM)
        .map(|(name, ms)| (name.to_string(), json!(ms * 1000)))
        .collect();
    cpu.into()
}

#[test]
fn slow_fast_slow_does_not_count_as_persistent() {
    let mut state = State::default();
    let slow = (2500.0, [330, 990, 500, 660, 160]);
    feed(&mut state, &[slow, (1500.0, CALM), slow, slow]);
    assert!(state.active.is_none() && state.slow_streak == 2);
}
