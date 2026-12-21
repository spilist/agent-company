use super::*;
use crate::workspace::worker::generated::Progress;
use crate::workspace::worker::progress::members::turn;
use std::collections::BTreeMap;

const MIN: u64 = 60_000;

fn sample(log: u64, head: &str, cpu: &[((i32, u64), u64)]) -> Evidence {
    Evidence {
        log: Some(log),
        head: Some(head.to_owned()),
        turn: None,
        cpu: cpu.iter().copied().collect(),
        supported: true,
        readable: true,
        since: Some(1_000),
    }
}

fn started(at: u64) -> State {
    let mut state = State::begin("1.1");
    assert!(state.fold(&sample(10, "a", &[((7, 1), 500)]), at));
    state
}

#[test]
fn a_first_sample_only_sets_the_baseline_dated_by_its_log_turn_or_start() {
    let state = started(10 * MIN);
    assert_eq!(state.advanced_at, 1_000);
    assert!(!state.readable);
    assert_eq!(state.class(state.sampled_at), Progress::Unknown);
    assert!(
        !state.quiet(state.sampled_at),
        "a baseline whose own processes already used CPU withholds the idle alert until a second sample"
    );
    let mut idle = State::begin("1.1");
    assert!(idle.fold(&sample(10, "a", &[]), 10 * MIN));
    assert!(
        idle.quiet(21 * MIN),
        "nothing of its own running and nothing dated since: quiet without a comparison"
    );
    assert!(!idle.quiet(20 * MIN));
    let mut waiting = State::begin("1.1");
    assert!(waiting.fold(&sample(10, "a", &[((8, 1), 3)]), 10 * MIN));
    assert!(
        waiting.quiet(21 * MIN),
        "an idle process of its own is no evidence of work"
    );
    let mut unsupported = State::begin("1.1");
    let none = Evidence {
        supported: false,
        readable: false,
        ..sample(10, "a", &[])
    };
    assert!(unsupported.fold(&none, MIN));
    assert!(unsupported.fold(&none, 2 * MIN));
    assert!(
        unsupported.quiet(30 * MIN),
        "without /proc the alert behaves as before slot evidence"
    );
    let mut partial = started(MIN);
    let missing = Evidence {
        readable: false,
        ..sample(10, "a", &[])
    };
    assert!(partial.fold(&missing, 30 * MIN));
    assert_eq!(partial.class(30 * MIN), Progress::Unknown);
    assert!(
        !partial.quiet(30 * MIN),
        "incomplete evidence never raises the alert"
    );
    assert!(!partial.stop(60 * MIN, 30 * MIN), "nor stops a turn");
}

#[test]
fn a_late_sample_changes_nothing() {
    let mut state = started(10 * MIN);
    assert!(state.fold(&sample(11, "a", &[((7, 1), 500)]), 12 * MIN));
    let kept = state.clone();
    assert!(!state.fold(&sample(99, "b", &[]), 11 * MIN));
    assert!(!state.fold(&sample(99, "b", &[]), 12 * MIN));
    assert_eq!(state, kept);
}

#[test]
fn processes_count_by_rate_so_idle_helpers_never_look_like_work() {
    let mut state = started(MIN);
    assert!(state.fold(&sample(10, "a", &[((7, 1), 510)]), 6 * MIN));
    assert!(state.kinds.is_empty());
    assert_eq!(state.advanced_at, 1_000);
    assert!(state.fold(&sample(10, "a", &[((7, 1), 2510)]), 7 * MIN));
    assert_eq!(state.kinds, [Kind::Cpu]);
    assert_eq!(state.advanced_at, 7 * MIN);
    let mut fine = started(MIN);
    assert!(fine.fold(&sample(10, "a", &[((7, 1), 505)]), 3 * MIN + MIN / 2));
    assert!(fine.fold(&sample(10, "a", &[((7, 1), 510)]), 6 * MIN));
    assert!(fine.kinds.is_empty());
    assert!(state.fold(&sample(10, "a", &[((7, 1), 2510), ((9, 2), 300)]), 8 * MIN));
    assert_eq!(state.kinds, [Kind::Cpu]);
    let burst = |every: u64| {
        let mut s = started(MIN);
        assert!(s.fold(&sample(10, "a", &[((7, 1), 530)]), MIN + every));
        assert!(s.fold(&sample(10, "a", &[((7, 1), 530)]), MIN + 2 * every));
        s.advanced_at
    };
    assert_eq!(
        burst(MIN),
        1_000,
        "a 30-tick burst is not work at either cadence"
    );
    assert_eq!(burst(5 * MIN), 1_000);
}

#[test]
fn a_log_or_commit_change_dates_progress_at_the_sample() {
    let mut state = started(MIN);
    assert!(state.fold(&sample(20, "a", &[((7, 1), 500)]), 2 * MIN));
    assert_eq!(
        (state.kinds.clone(), state.advanced_at),
        (vec![Kind::Log], 2 * MIN)
    );
    assert!(state.fold(&sample(20, "b", &[((7, 1), 500)]), 3 * MIN));
    assert_eq!(
        (state.kinds.clone(), state.advanced_at),
        (vec![Kind::Head], 3 * MIN)
    );
}

#[test]
fn a_stall_candidate_that_advances_shows_recovered_even_if_seen_only_between_samples() {
    let mut state = started(MIN);
    assert!(state.fold(&sample(20, "a", &[]), 2 * MIN));
    assert_eq!(state.class(state.sampled_at), Progress::Running);
    assert!(state.fold(&sample(20, "a", &[]), 21 * MIN));
    assert_eq!(state.class(state.sampled_at), Progress::Running);
    assert_eq!(state.class(22 * MIN), Progress::Candidate);
    assert!(state.fold(&sample(30, "a", &[]), 25 * MIN));
    assert_eq!(state.class(state.sampled_at), Progress::Recovered);
}

#[test]
fn quiet_and_stop_follow_the_evidence_and_live_processes() {
    let mut state = started(MIN);
    assert!(state.fold(&sample(20, "a", &[((7, 1), 500)]), 2 * MIN));
    assert!(!state.quiet(10 * MIN));
    assert!(state.quiet(22 * MIN));
    assert!(state.alive);
    assert!(
        !state.stop(40 * MIN, 30 * MIN),
        "a live process of its own keeps the turn"
    );
    assert!(state.fold(&sample(20, "a", &[]), 3 * MIN));
    assert!(!state.alive);
    assert!(!state.stop(31 * MIN, 30 * MIN));
    assert!(state.stop(32 * MIN, 30 * MIN));
}

#[test]
fn a_stop_needs_a_fresh_sample_that_still_shows_nothing_of_its_own_alive() {
    let mut quiet = started(MIN);
    assert!(quiet.fold(&sample(20, "a", &[]), 2 * MIN));
    let mut started_late = quiet.clone();
    assert!(started_late.fold(&sample(20, "a", &[((9, 9), 0)]), 33 * MIN));
    assert!(quiet.stop(33 * MIN, 30 * MIN));
    assert!(!confirm_stop(
        Some(quiet.clone()),
        || Some(started_late),
        33 * MIN,
        30 * MIN
    ));
    assert!(!confirm_stop(
        Some(quiet.clone()),
        || None,
        33 * MIN,
        30 * MIN
    ));
    assert!(confirm_stop(
        Some(quiet.clone()),
        || Some(quiet),
        33 * MIN,
        30 * MIN
    ));
}

#[test]
fn a_corrupt_record_time_is_unknown_and_never_panics() {
    let mut state = started(MIN);
    assert!(state.fold(&sample(20, "a", &[]), 2 * MIN));
    state.advanced_at = u64::MAX;
    assert_eq!(state.class(state.sampled_at), Progress::Unknown);
    assert!(!state.stop(40 * MIN, 30 * MIN));
}

#[test]
fn a_working_turn_dates_progress_and_a_new_claim_is_dated_from_its_start() {
    let mut state = State::begin("1.1");
    let at = |turn, since| Evidence {
        turn,
        since: Some(since),
        ..sample(10, "a", &[])
    };
    assert!(state.fold(&at(None, 50 * MIN), 51 * MIN));
    assert_eq!(
        state.advanced_at,
        50 * MIN,
        "claim start, not an old HEAD commit"
    );
    assert!(state.fold(&at(Some(52 * MIN), 50 * MIN), 52 * MIN));
    assert_eq!(
        (state.kinds.clone(), state.advanced_at),
        (vec![Kind::Turn], 52 * MIN)
    );
}

#[test]
fn pass_and_survey_date_a_pane_baseline_from_the_same_turn_and_claim_start() {
    let dir = tempfile::tempdir().unwrap();
    let tree = dir.path().join("tree");
    let files = tree.join(".worker/.ac");
    fs::create_dir_all(&files).unwrap();
    let record = serde_json::json!({"pid": 123});
    let worker = files.join("worker.json");
    fs::write(&worker, b"{}").unwrap();
    let started = 10 * MIN;
    let turn = 12 * MIN;
    let now = 13 * MIN;
    fs::OpenOptions::new()
        .write(true)
        .open(&worker)
        .unwrap()
        .set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_millis(started))
        .unwrap();
    let git = |args: &[&str]| {
        assert!(
            std::process::Command::new("git")
                .arg("-C")
                .arg(&tree)
                .args(args)
                .status()
                .unwrap()
                .success()
        );
    };
    git(&["init", "-q"]);
    git(&[
        "-c",
        "user.name=t",
        "-c",
        "user.email=t@t",
        "commit",
        "-q",
        "--allow-empty",
        "-m",
        "base",
    ]);
    let pane: crate::workspace::delivery::overlord::Pane =
        serde_json::from_value(serde_json::json!({
            "pane":"%1","state":"working","state_approx":false,"pending_questions":0,
            "session_id":null,"latest_request":null,
            "task":{"started_at":turn,"finished_at":null}
        }))
        .unwrap();
    let pass = pane_claim(
        "1.1",
        &tree,
        &files,
        &record,
        Some(&pane),
        Some("sortie".into()),
        now,
    );
    let survey = pane_claim("1.1", &tree, &files, &record, Some(&pane), None, now);
    assert_eq!((pass.turn, pass.started), (Some(turn), Some(started)));
    assert_eq!((survey.turn, survey.started), (pass.turn, pass.started));
    let processes = Processes {
        list: Vec::new(),
        readable: true,
        complete: true,
    };
    let sampled = evidence(&processes, &pass);
    assert!(sampled.readable);
    assert_eq!(sampled.since, Some(turn));
    let mut state = State::begin("1.1");
    assert!(state.fold(&sampled, now));
    assert_eq!(state.advanced_at, turn);
    assert_eq!(state.class(now), Progress::Unknown);
    assert!(state.fold(&evidence(&processes, &survey), now + MIN));
    assert_eq!(state.advanced_at, turn);
    assert_eq!(state.class(now + MIN), Progress::Running);
}

fn process(pid: i32, parent: i32, cwd: &str) -> Process {
    Process {
        pid,
        parent,
        start: pid as u64,
        ticks: 100,
        cwd: Some(cwd.into()),
    }
}

#[test]
fn only_the_members_own_processes_count_and_never_the_agent_itself() {
    let processes = Processes {
        complete: true,
        list: vec![
            process(10, 1, "/elsewhere"),
            process(11, 10, "/slot/tree"),
            process(12, 11, "/tmp"),
            process(13, 12, "/tmp"),
            process(20, 1, "/elsewhere"),
            process(30, 1, "/slot/tree/web"),
            process(40, 11, "/slot/tree"),
        ],
        readable: true,
    };
    let found: Vec<i32> = processes
        .members(Path::new("/slot/tree"), Some(10), &[40])
        .keys()
        .map(|(pid, _)| *pid)
        .collect();
    assert_eq!(found, [12, 13, 30]);
    let none: BTreeMap<_, _> = processes.members(Path::new("/other"), None, &[]);
    assert!(none.is_empty());
}

#[test]
fn a_stat_line_with_spaces_in_its_name_parses_and_a_zombie_is_skipped() {
    let line = "42 (a b) S 7 42 42 0 -1 0 0 0 0 0 30 12 0 0 20 0 1 0 999 0 0";
    let p = parse_stat(42, line).unwrap();
    assert_eq!((p.parent, p.ticks, p.start), (7, 42, 999));
    assert!(parse_stat(42, &line.replace(") S", ") Z")).is_none());
}

#[test]
fn a_record_of_another_claim_is_never_read_as_this_one() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(RECORD);
    save(&path, &started(MIN)).unwrap();
    assert!(load(&path, "1.1").is_some());
    assert!(load(&path, "1.2").is_none(), "a new claim starts fresh");
}

#[test]
fn a_turn_binding_is_written_only_beside_a_cron_marker_for_its_claim() {
    let dir = tempfile::tempdir().unwrap();
    let binding = dir.path().join(CRON_MEMBER);
    assert!(
        write_binding(&binding, "task", "sortie").is_err(),
        "no marker"
    );
    fs::write(dir.path().join("cron-wake.json"), r#"{"token":"3.7"}"#).unwrap();
    assert!(write_binding(&dir.path().join("elsewhere.json"), "task", "sortie").is_err());
    write_binding(&binding, "task", "sortie").unwrap();
    let written: serde_json::Value = serde_json::from_slice(&fs::read(&binding).unwrap()).unwrap();
    assert_eq!(
        written,
        serde_json::json!({"claim":"3.7","task":"task","sortie":"sortie"})
    );
}

#[test]
fn processes_are_judged_over_the_same_five_minutes_whatever_the_cadence() {
    let steady = |every: u64| {
        let mut s = started(MIN);
        let mut ticks = 500;
        let mut at = MIN;
        while at < 11 * MIN {
            at += every;
            ticks += 30 * every / MIN;
            assert!(s.fold(&sample(10, "a", &[((7, 1), ticks)]), at));
        }
        s.advanced_at >= 6 * MIN
    };
    assert!(
        steady(MIN),
        "30 ticks a minute is work at one-minute samples"
    );
    assert!(steady(5 * MIN), "and at five-minute samples");
    let burst = |every: u64| {
        let mut s = started(MIN);
        assert!(s.fold(&sample(10, "a", &[((7, 1), 560)]), MIN + every));
        assert!(s.fold(&sample(10, "a", &[((7, 1), 560)]), MIN + 2 * every));
        s.advanced_at
    };
    assert_eq!(
        burst(MIN),
        1_000,
        "a 60-tick burst is work at neither cadence"
    );
    assert_eq!(burst(5 * MIN), 1_000);
}

#[test]
fn incomplete_evidence_neither_raises_nor_clears_the_idle_alert() {
    let mut state = started(MIN);
    assert!(state.fold(&sample(20, "a", &[]), 2 * MIN));
    let missing = Evidence {
        readable: false,
        ..sample(20, "a", &[])
    };
    assert!(state.fold(&missing, 30 * MIN));
    assert!(!state.quiet(30 * MIN));
    assert!(!state.moved_recently(30 * MIN));
    assert!(state.fold(&sample(30, "a", &[]), 31 * MIN));
    assert!(
        state.moved_recently(31 * MIN),
        "real progress after it closes the alert"
    );
}

#[test]
fn a_stuck_working_turn_is_not_progress_and_a_new_turn_is() {
    let pane = |state: &str, started: u64| -> crate::workspace::delivery::overlord::Pane {
        serde_json::from_value(
            serde_json::json!({"pane":"%1","state":state,"state_approx":false,
            "pending_questions":0,"session_id":null,"latest_request":null,
            "task":{"started_at":started,"finished_at":started - 10}}),
        )
        .unwrap()
    };
    assert_eq!(turn(&pane("working", 5 * MIN), 9 * MIN), Some(5 * MIN));
    assert_eq!(turn(&pane("working", 5 * MIN), 30 * MIN), Some(5 * MIN));
    assert_eq!(turn(&pane("idle", 7 * MIN), 30 * MIN), Some(7 * MIN));
}

#[test]
fn a_record_of_an_earlier_sortie_is_not_this_sorties() {
    let mut state = started(MIN);
    state.sortie = Some("a".into());
    assert!(fits(&state, &None));
    assert!(fits(&state, &Some("a".into())));
    assert!(
        !fits(&state, &Some("b".into())),
        "a re-take starts a fresh record"
    );
}

#[test]
fn a_process_of_unknown_place_started_after_the_launcher_makes_the_sample_incomplete() {
    let mut late = process(50, 1, "/x");
    late.cwd = None;
    let mut old = process(5, 1, "/x");
    old.cwd = None;
    let make = |extra: Process| Processes {
        complete: true,
        readable: true,
        list: vec![
            process(10, 1, "/elsewhere"),
            process(11, 10, "/slot/tree"),
            extra,
        ],
    };
    let tree = Path::new("/slot/tree");
    assert!(make(old).complete_for(tree, Some(10), &[]));
    assert!(!make(late).complete_for(tree, Some(10), &[]));
}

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
