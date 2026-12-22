use super::tests::{MIN, sample, started};
use super::*;

#[test]
fn an_unreadable_sample_between_two_equal_readings_is_no_recovery() {
    let stalled = || {
        let mut s = started(MIN);
        assert!(s.fold(&sample(10, "a", &[((7, 1), 500)]), 2 * MIN));
        assert!(s.fold(&sample(10, "a", &[((7, 1), 500)]), 30 * MIN));
        assert!(s.quiet(30 * MIN), "the stall is an open alert");
        s
    };
    let failed = |keep_log: bool, keep_head: bool, cpu: &[((i32, u64), u64)]| Evidence {
        log: keep_log.then_some(10),
        head: keep_head.then(|| "a".to_owned()),
        readable: false,
        ..sample(10, "a", cpu)
    };
    for (what, lost) in [
        ("head", failed(true, false, &[((7, 1), 500)])),
        ("log", failed(false, true, &[((7, 1), 500)])),
        ("processes", failed(true, true, &[])),
        ("everything", failed(false, false, &[])),
    ] {
        let mut state = stalled();
        assert!(state.fold(&lost, 31 * MIN));
        assert!(
            !state.moved_recently(31 * MIN),
            "{what}: unknown is no progress"
        );
        assert!(state.fold(&sample(10, "a", &[((7, 1), 500)]), 32 * MIN));
        assert_eq!(
            state.advanced_at, 1_000,
            "{what}: the same readings after a failure moved nothing"
        );
        assert!(state.quiet(32 * MIN), "{what}: the open alert stays open");
        assert!(
            !state.moved_recently(32 * MIN),
            "{what}: and is not a recovery"
        );
        assert!(state.fold(&sample(10, "b", &[((7, 1), 500)]), 33 * MIN));
        assert!(
            state.moved_recently(33 * MIN),
            "{what}: a real change after it still recovers"
        );
    }
}

#[test]
fn a_baseline_that_never_read_a_head_or_log_is_nothing_to_compare_with() {
    let mut state = State::begin("1.1");
    let blind = Evidence {
        log: None,
        head: None,
        readable: false,
        ..sample(10, "a", &[])
    };
    assert!(state.fold(&blind, MIN));
    assert!(state.fold(&sample(10, "a", &[]), 2 * MIN));
    assert!(
        state.kinds.is_empty() && state.advanced_at == 1_000,
        "the first successful reading is a baseline, not progress"
    );
}

#[test]
fn evidence_first_read_after_a_blind_sample_is_a_baseline_for_turn_and_processes() {
    let blind = Evidence {
        readable: false,
        turn: None,
        ..sample(10, "a", &[])
    };
    let mut state = State::begin("1.1");
    assert!(state.fold(&blind, MIN));
    let seen = Evidence {
        turn: Some(30_000),
        ..sample(10, "a", &[((7, 1), 5_000)])
    };
    assert!(state.fold(&seen, 2 * MIN));
    assert!(
        state.kinds.is_empty() && state.advanced_at == 1_000,
        "a turn and accumulated ticks first seen after a blind sample moved nothing: {:?}",
        state.kinds
    );
    let more = Evidence {
        turn: Some(30_000),
        ..sample(10, "a", &[((7, 1), 5_200)])
    };
    assert!(state.fold(&more, 3 * MIN));
    assert!(state.kinds.contains(&Kind::Cpu), "later ticks still count");
}

#[test]
fn an_old_turn_that_only_became_visible_is_no_progress_but_a_new_one_is() {
    let seen = |turn| Evidence {
        turn,
        ..sample(10, "a", &[])
    };
    let mut state = State::begin("1.1");
    assert!(state.fold(&seen(None), 10 * MIN));
    assert!(state.fold(&seen(Some(2 * MIN)), 11 * MIN));
    assert!(state.kinds.is_empty(), "a turn from before the last sample");
    let mut fresh = State::begin("1.1");
    assert!(fresh.fold(&seen(None), 10 * MIN));
    assert!(fresh.fold(&seen(Some(10 * MIN + 30_000)), 11 * MIN));
    assert_eq!(fresh.kinds, vec![Kind::Turn], "a turn begun since it");
}

#[test]
fn a_delayed_reading_of_an_earlier_turn_never_recovers_a_stalled_member() {
    let seen = |turn: u64| Evidence {
        turn: Some(turn),
        ..sample(10, "a", &[])
    };
    let mut state = State::begin("1.1");
    assert!(state.fold(&seen(10 * MIN), 11 * MIN));
    assert!(state.fold(&seen(10 * MIN), 12 * MIN));
    assert!(state.fold(&seen(10 * MIN), 35 * MIN));
    assert!(state.quiet(35 * MIN), "the stall is an open alert");
    let stalled = state.advanced_at;
    for (late, at) in [(5 * MIN, 36), (10 * MIN, 37), (9 * MIN, 38), (10 * MIN, 39)] {
        assert!(state.fold(&seen(late), at * MIN));
        assert_eq!(
            (state.advanced_at, state.moved_recently(at * MIN)),
            (stalled, false),
            "turn {late} read at minute {at} is not newer than the newest turn seen"
        );
    }
    assert!(state.fold(&seen(10 * MIN + 1), 40 * MIN));
    assert_eq!(
        (state.kinds.clone(), state.advanced_at),
        (vec![Kind::Turn], 40 * MIN)
    );
    assert!(
        state.moved_recently(40 * MIN),
        "a turn newer than every one seen"
    );
}

#[test]
fn an_older_process_first_seen_in_the_slot_brings_no_work_of_its_own_past() {
    let listed = |cpu: &[((i32, u64), u64)], newest| Evidence {
        newest: Some(newest),
        ..sample(10, "a", cpu)
    };
    let mut state = State::begin("1.1");
    assert!(state.fold(&listed(&[], 50), MIN));
    assert!(state.fold(&listed(&[], 50), 2 * MIN));
    assert!(state.fold(&listed(&[], 50), 30 * MIN));
    assert!(state.quiet(30 * MIN), "the stall is an open alert");
    for start in [40, 50] {
        assert!(state.fold(&listed(&[((9, start), 5_000)], 50), (start + 1) * MIN));
        assert!(
            !state.moved_recently((start + 1) * MIN),
            "a process started by tick {start}, before the last listing's newest, worked earlier"
        );
        state.cpu.clear();
    }
    assert!(state.fold(&listed(&[((9, 51), 5_000)], 51), 52 * MIN));
    assert_eq!(
        state.kinds,
        vec![Kind::Cpu],
        "one started since that listing"
    );
}
