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
    let recovery = state.pending.last().unwrap().recovery_body(true);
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

fn unread(id: &str, ms: f64) -> Row {
    let mut build = timing::Build::paired(1_000_000, 1_000_000);
    build.confirmation = None;
    Row {
        build: Some(to_raw_value(&build).unwrap()),
        ..install(id, ms, 1_000_000)
    }
}

#[test]
fn a_quieter_sample_of_the_same_slow_release_neither_closes_nor_becomes_the_baseline() {
    let healthy = install("healthy", 1584., 1_584_000);
    let slow = install("slow", 2534., 1_584_000);
    let mut state = State::default();
    state.record(Some("origin"), Some(&healthy), &slow, true, false, false);
    let mut last = slow;
    for quiet in [
        install("same", 2300., 2_300_000),
        unread("unread", 1500.),
        install("quiet", 2300., 2_300_000),
    ] {
        state.record(Some("origin"), Some(&last), &quiet, true, false, false);
        last = quiet;
    }
    assert_eq!(events(&state), [("slow", false), ("same", false)]);
    assert!(state.pending[1].standing().contains("stays open"));
    assert_eq!(state.active.as_ref().unwrap().rev, "healthy");
    let again = install("again", 2534., 2_534_000);
    state.record(Some("origin"), Some(&last), &again, true, false, false);
    let persists = state.pending.last().unwrap();
    assert_eq!(persists.standing(), "Regression persists.");
    assert_eq!(
        (persists.id.as_str(), persists.baseline.ms),
        ("again", 1584.)
    );
    let fixed = install("fixed", 1590., 2_534_000);
    state.record(Some("origin"), Some(&again), &fixed, true, false, false);
    assert_eq!(events(&state).last(), Some(&("fixed", true)));
    assert!(state.active.is_none());
}

#[test]
fn an_unread_comparison_does_not_withdraw_a_proven_recovery() {
    let dir = tempfile::tempdir().unwrap();
    let healthy = install("healthy", 1000., 1_000_000);
    let slow = install("slow", 2000., 1_000_000);
    let fixed = install("fixed", 1000., 2_000_000);
    let mut state = State::default();
    state.record(Some("origin"), Some(&healthy), &slow, true, false, false);
    state.record(Some("origin"), Some(&slow), &fixed, true, false, false);
    valid_origins(dir.path(), &[]);
    state
        .supersede_recovery(dir.path(), &unread("later", 1000.), None)
        .unwrap();
    assert_eq!(events(&state).last(), Some(&("fixed", true)));
}

#[test]
fn a_slow_install_the_pairs_did_not_confirm_is_compared_once_more_with_the_healthy_release() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    for rev in ["healthy", "slow"] {
        let release = root.join("runtime/releases").join(rev);
        fs::create_dir_all(&release).unwrap();
        fs::write(release.join("ac"), "").unwrap();
    }
    fs::create_dir_all(root.join("evidence")).unwrap();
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
        state.record(Some("origin"), Some(&healthy), &missed, true, false, false);
        assert!(state.pending.is_empty());
        assert_eq!(compared(&state, "next"), release("healthy"));
        let mut confirmed = state.clone();
        confirmed.record(Some("origin"), Some(&missed), &next, true, false, false);
        assert_eq!(events(&confirmed), [("next", false)]);
        assert_eq!(confirmed.pending[0].baseline.rev, "healthy");
        let still = install("next", 2000., 1_900_000);
        state.record(Some("origin"), Some(&missed), &still, true, false, false);
        assert!(state.pending.is_empty());
        assert_eq!(compared(&state, "later"), slow_release);
    }
}
