use super::*;

fn install(id: &str, ms: f64, previous_us: u64) -> Row {
    let build = timing::Build::paired(previous_us, (ms * 1000.) as u64);
    row(id, Some(ms), ms, Some(build))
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
    record_then_restart(&mut state, Some(&contended()), &slow);
    assert_eq!(events(&state), [("slow", false)]);
    record_then_restart(&mut state, Some(&slow), &same);
    assert_eq!(events(&state), [("slow", false)]);
    assert!(state.active.is_some());
    record_then_restart(&mut state, Some(&same), &fixed);
    assert_eq!(events(&state).last(), Some(&("fixed", true)));
    assert!(state.active.is_none());
    let event = state.pending.last().unwrap();
    assert!(event.recovery_body(false).contains("stays open"));
    let recovery = event.recovery_body(true);
    assert!(recovery.contains("Recovery confirmed"), "{recovery}");
    assert!(recovery.contains("(2515.000 ms)"), "{recovery}");
    assert!(recovery.contains("history does not show"), "{recovery}");
}

#[test]
fn replayed_opening_and_improvement_keep_their_evidence() {
    let dir = store(&["valid"]);
    let root = dir.path();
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
    let dir = unreadable_store();
    let root = dir.path();
    for (ms, build) in [
        (2515., timing::Build::paired(2_515_000, 2_515_000)),
        (3200., timing::Build::paired(1_584_000, 3_200_000)),
    ] {
        add(root, ms, None, build);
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
    record_then_restart(&mut state, Some(&healthy), &slow_start);
    record_then_restart(&mut state, Some(&slow_start), &unchanged);
    assert_eq!(events(&state), [("slow-start", false)]);
    record_then_restart(&mut state, Some(&unchanged), &fixed);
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
    record_then_restart(&mut state, Some(&healthy), &slow);
    record_then_restart(&mut state, Some(&slow), &fixed);
    state.pending.clear();
    record_then_restart(&mut state, Some(&fixed), &again);
    assert_eq!(events(&state), [("again", false)]);
    assert_eq!(state.pending[0].baseline.id, "again");
}

fn unread(id: &str, ms: f64) -> Row {
    row(id, Some(ms), ms, Some(unavailable()))
}

#[test]
fn a_quieter_sample_of_the_same_slow_release_neither_closes_nor_becomes_the_baseline() {
    let healthy = install("healthy", 1584., 1_584_000);
    let slow = install("slow", 2534., 1_584_000);
    let mut state = State::default();
    record_then_restart(&mut state, Some(&healthy), &slow);
    let mut last = slow;
    for quiet in [
        install("same", 2300., 2_300_000),
        unread("unread", 1500.),
        install("quiet", 2300., 2_300_000),
    ] {
        record_then_restart(&mut state, Some(&last), &quiet);
        last = quiet;
    }
    assert_eq!(events(&state), [("slow", false), ("same", false)]);
    assert!(state.pending[1].standing().contains("stays open"));
    assert_eq!(state.active.as_ref().unwrap().rev, "healthy");
    let again = install("again", 2534., 2_534_000);
    record_then_restart(&mut state, Some(&last), &again);
    let persists = state.pending.last().unwrap();
    assert_eq!(persists.standing(), "Regression persists.");
    assert_eq!(
        (persists.id.as_str(), persists.baseline.ms),
        ("again", 1584.)
    );
    let fixed = install("fixed", 1590., 2_534_000);
    record_then_restart(&mut state, Some(&again), &fixed);
    assert_eq!(events(&state).last(), Some(&("fixed", true)));
    assert!(state.active.is_none());
}

#[test]
fn an_unread_comparison_does_not_withdraw_a_proven_recovery() {
    let dir = store(&[]);
    let healthy = install("healthy", 1000., 1_000_000);
    let slow = install("slow", 2000., 1_000_000);
    let fixed = install("fixed", 1000., 2_000_000);
    let mut state = State::default();
    record_then_restart(&mut state, Some(&healthy), &slow);
    record_then_restart(&mut state, Some(&slow), &fixed);
    state
        .supersede_recovery(dir.path(), &unread("later", 1000.), None)
        .unwrap();
    assert_eq!(events(&state).last(), Some(&("fixed", true)));
}

#[test]
fn a_slow_install_the_pairs_did_not_confirm_is_compared_once_more_with_the_healthy_release() {
    let dir = unreadable_store();
    let root = dir.path();
    for rev in ["healthy", "slow"] {
        let release = root.join("runtime/releases").join(rev);
        fs::create_dir_all(&release).unwrap();
        fs::write(release.join("ac"), "").unwrap();
    }
    let release = |rev: &str| root.join("runtime/releases").join(rev).join("ac");
    let slow_release = release("slow");
    let compared = |state: &State, revision: &str| {
        let row = Row {
            state: Some(state.clone()),
            ..install("last", 1., 1)
        };
        write_rows_atomic(&series_file(root), &[row]).unwrap();
        confirmation::compared_with(root, revision, Some(&slow_release)).unwrap()
    };
    let healthy = install("healthy", 1000., 1_000_000);
    let unlucky = install("slow", 2000., 1_900_000);
    let next = install("next", 2000., 1_000_000);
    for missed in [unread("slow", 2000.), unlucky] {
        let mut state = State::default();
        record_then_restart(&mut state, Some(&healthy), &missed);
        assert!(state.pending.is_empty());
        assert_eq!(compared(&state, "next"), release("healthy"));
        let mut confirmed = state.clone();
        record_then_restart(&mut confirmed, Some(&missed), &next);
        assert_eq!(events(&confirmed), [("next", false)]);
        assert_eq!(confirmed.pending[0].baseline.rev, "healthy");
        let still = install("next", 2000., 1_900_000);
        record_then_restart(&mut state, Some(&missed), &still);
        assert!(state.pending.is_empty());
        assert_eq!(compared(&state, "later"), slow_release);
    }
}
