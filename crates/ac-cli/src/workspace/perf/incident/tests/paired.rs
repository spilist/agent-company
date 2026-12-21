use super::*;

fn install(id: &str, ms: f64, previous_us: u64) -> Row {
    let current_us = (ms * 1000.) as u64;
    Row {
        id: id.into(),
        state: None,
        local_ms: None,
        ci: None,
        build: Some(to_raw_value(&timing::Build::paired(previous_us, current_us)).unwrap()),
        first_ms: Some(ms),
        rev: id.into(),
        at: now_secs(),
        ms,
    }
}

fn contended() -> Row {
    install("contended", 2515., 2_515_000)
}

fn events(state: &State) -> Vec<(&str, bool)> {
    state
        .pending
        .iter()
        .map(|e| (e.id.as_str(), e.recovered))
        .collect()
}

#[test]
fn reproduced_regression_opens_below_an_inflated_history_and_stays_until_fixed() {
    let slow = install("slow", 3200., 1_584_000);
    let same = install("same", 3200., 3_200_000);
    let fixed = install("fixed", 1590., 3_200_000);
    let mut state = State::default();
    state.record(
        Some("origin"),
        Some(&contended()),
        &slow,
        true,
        false,
        false,
    );
    assert_eq!(events(&state), [("slow", false)]);
    state.record(Some("origin"), Some(&slow), &same, true, false, false);
    assert_eq!(events(&state), [("slow", false)]);
    assert!(state.active.is_some());
    state.record(Some("origin"), Some(&same), &fixed, true, false, false);
    assert_eq!(events(&state).last(), Some(&("fixed", true)));
    assert!(state.active.is_none());
    let recovery = state.pending.last().unwrap().recovery_body();
    assert!(recovery.contains("(2515.000 ms)"), "{recovery}");
    assert!(recovery.contains("history does not show"), "{recovery}");
}

#[test]
fn replayed_opening_and_improvement_keep_their_evidence() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    valid_origins(root, &["valid"]);
    let slow = install("slow", 3200., 1_584_000);
    let same = install("same", 3200., 3_200_000);
    let fixed = install("fixed", 1590., 3_200_000);
    let mut state = State::default();
    state.record(Some("valid"), Some(&contended()), &slow, true, false, true);
    state.retry_validation(root).unwrap();
    assert_eq!(events(&state), [("slow", false)]);
    state.record(Some("valid"), Some(&slow), &same, true, false, false);
    assert_eq!(events(&state), [("slow", false)]);
    state.record(Some("valid"), Some(&same), &fixed, true, false, true);
    state.retry_validation(root).unwrap();
    assert_eq!(events(&state), [("slow", false), ("fixed", true)]);
    assert!(state.active.is_none());
}

#[test]
fn a_reproduced_regression_under_an_inflated_history_shows_attention() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    for (ms, build) in [
        (2515., timing::Build::paired(2_515_000, 2_515_000)),
        (3200., timing::Build::paired(1_584_000, 3_200_000)),
    ] {
        append_with_validation(root, "same", ms, None, false, false, Some(build)).unwrap();
    }
    let shown = status(root);
    assert_eq!(shown.level, Level::Attention, "{}", shown.summary);
}

#[test]
fn a_fixed_build_closes_even_when_the_pairs_time_more_than_the_snapshot() {
    let healthy = install("healthy", 1000., 1_200_000);
    let slow_start = install("slow-start", 1000., 500_000);
    let unchanged = install("unchanged", 1000., 1_000_000);
    let fixed = install("fixed", 1000., 2_200_000);
    let mut state = State::default();
    state.record(
        Some("origin"),
        Some(&healthy),
        &slow_start,
        true,
        false,
        false,
    );
    state.record(
        Some("origin"),
        Some(&slow_start),
        &unchanged,
        true,
        false,
        false,
    );
    assert_eq!(events(&state), [("slow-start", false)]);
    state.record(Some("origin"), Some(&unchanged), &fixed, true, false, false);
    assert_eq!(events(&state).last(), Some(&("fixed", true)));
    assert!(state.active.is_none());
}

#[test]
fn a_regression_after_a_delivered_recovery_opens_separate_work() {
    let healthy = install("healthy", 1000., 1_000_000);
    let slow = install("slow", 2000., 1_000_000);
    let fixed = install("fixed", 1000., 2_000_000);
    let again = install("again", 2000., 1_000_000);
    let mut state = State::default();
    state.record(Some("origin"), Some(&healthy), &slow, true, false, false);
    state.record(Some("origin"), Some(&slow), &fixed, true, false, false);
    state.pending.clear();
    state.record(Some("origin"), Some(&fixed), &again, true, false, false);
    assert_eq!(events(&state), [("again", false)]);
    assert_eq!(state.pending[0].baseline.id, "again");
}

#[test]
fn an_incident_main_closed_no_longer_holds_the_status() {
    for phase in ["accepted", "cancelled"] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let mut state = State::default();
        let slow = install("slow", 3200., 1_584_000);
        state.record(
            Some("origin"),
            Some(&contended()),
            &slow,
            true,
            false,
            false,
        );
        let db = rusqlite::Connection::open(root.join("journal.sqlite3")).unwrap();
        db.execute_batch("CREATE TABLE tasks(id TEXT, document TEXT)")
            .unwrap();
        db.execute(
            "INSERT INTO tasks VALUES ('ws-state-build-slow', ?1)",
            [json!({"state":{"phase":phase}}).to_string()],
        )
        .unwrap();
        state.retry_validation(root).unwrap();
        assert!(state.active.is_none(), "{phase}");
        assert!(state.pending.is_empty(), "{phase}");
    }
}
