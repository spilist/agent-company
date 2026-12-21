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
    assert_eq!(events(&state), [("slow", false), ("same", false)]);
    assert!(state.active.is_some());
    state.record(Some("origin"), Some(&same), &fixed, true, false, false);
    assert_eq!(events(&state).last(), Some(&("fixed", true)));
    assert!(state.active.is_none());
    let recovery = state.pending.last().unwrap().recovery_body();
    assert!(recovery.contains("(2515.000 ms)"), "{recovery}");
    assert!(recovery.contains("1584.000 ms"), "{recovery}");
}

#[test]
fn replayed_opening_and_queued_recovery_keep_the_paired_baseline() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    valid_origins(root, &["valid"]);
    let slow = install("slow", 3200., 1_584_000);
    let same = install("same", 3200., 3_200_000);
    let mut state = State::default();
    state.record(Some("valid"), Some(&contended()), &slow, true, false, true);
    state.retry_validation(root).unwrap();
    assert_eq!(events(&state), [("slow", false)]);
    state.record(Some("valid"), Some(&slow), &same, true, false, false);
    assert_eq!(events(&state), [("slow", false), ("same", false)]);

    let fixed = install("fixed", 1590., 3_200_000);
    state.record(Some("valid"), Some(&same), &fixed, true, false, false);
    state.supersede_recovery(root, &same, Some(false)).unwrap();
    assert_eq!(events(&state), [("slow", false), ("same", false)]);
    assert!(state.active.is_some());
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
