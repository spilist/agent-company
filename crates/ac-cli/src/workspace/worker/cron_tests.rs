
use super::*;

fn limits(wall: u64, stall: u64) -> Limits {
    Limits {
        wall: Duration::from_secs(wall),
        stall: Duration::from_secs(stall),
    }
}

#[test]
fn the_installed_unit_gives_the_wake_its_slot_count_and_runs_this_command() {
    let unit = include_str!("../../../../../deploy/agent-company-member@.service");
    assert!(
        unit.lines()
            .any(|line| line == "Environment=AC_SLOT_COUNT=16")
    );
    assert!(unit.contains(" worker cron "));
    let timer = include_str!("../../../../../deploy/agent-company-member@.timer");
    assert!(
        timer
            .lines()
            .any(|line| line == "Unit=agent-company-member@%i.service")
    );
}

#[test]
fn a_running_turn_pings_until_it_is_over_and_a_failed_ping_does_not_stop_it() {
    let over = std::sync::atomic::AtomicBool::new(false);
    let pings = std::sync::atomic::AtomicUsize::new(0);
    std::thread::scope(|scope| {
        scope.spawn(|| {
            heartbeat(&over, Duration::from_millis(20), || {
                pings.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                Err("unreachable controller".into())
            })
        });
        while pings.load(std::sync::atomic::Ordering::Relaxed) < 3 {
            std::thread::sleep(Duration::from_millis(5));
        }
        over.store(true, std::sync::atomic::Ordering::Relaxed);
    });
    let after = pings.load(std::sync::atomic::Ordering::Relaxed);
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!(
        pings.load(std::sync::atomic::Ordering::Relaxed),
        after,
        "no ping after the turn"
    );
    assert!(
        HEARTBEAT < Duration::from_secs(1800) / 3,
        "three pings fit in the default threshold"
    );
}

#[test]
fn a_turn_pings_before_the_first_interval() {
    let over = std::sync::atomic::AtomicBool::new(false);
    let pings = std::sync::atomic::AtomicUsize::new(0);
    std::thread::scope(|scope| {
        scope.spawn(|| {
            heartbeat(&over, Duration::from_secs(60), || {
                pings.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                Ok(json!({}))
            })
        });
        let began = Instant::now();
        while pings.load(std::sync::atomic::Ordering::Relaxed) == 0 {
            if began.elapsed() >= Duration::from_secs(2) {
                over.store(true, std::sync::atomic::Ordering::Relaxed);
                panic!("no immediate ping");
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        over.store(true, std::sync::atomic::Ordering::Relaxed);
    });
}

#[test]
fn the_minimum_silence_threshold_outlasts_a_wake_and_three_heartbeats() {
    use crate::workspace::worker::machines::silence::{
        MIN_SILENCE_SECONDS, SESSION_RECORD_INTERVAL,
    };
    let timer = include_str!("../../../../../deploy/agent-company-member@.timer");
    assert!(timer.lines().any(|line| line == "OnCalendar=*:0/10"));
    assert!(timer.lines().any(|line| line == "RandomizedDelaySec=20"));
    assert!(!timer.lines().any(|line| line.starts_with("AccuracySec=")));
    let wake = Duration::from_secs(10 * 60);
    let jitter = Duration::from_secs(20 + 60);
    let minimum = Duration::from_secs(MIN_SILENCE_SECONDS);
    assert!(
        wake + jitter < minimum + SESSION_RECORD_INTERVAL,
        "the next wake can be heard before silence"
    );
    assert!(
        HEARTBEAT * 3 + Duration::from_secs(crate::workspace::client::CALL_SECONDS) <= minimum,
        "recording coalescence plus two missed heartbeats and a timed-out third arrive before silence"
    );
}

#[test]
fn a_configured_threshold_below_the_minimum_is_raised_to_it_and_large_values_saturate() {
    use crate::workspace::worker::machines::silence::{MIN_SILENCE_SECONDS, threshold_ms};
    assert_eq!(threshold_ms(None), 1800 * 1000);
    assert_eq!(threshold_ms(Some("nonsense")), 1800 * 1000);
    assert_eq!(threshold_ms(Some("0")), 1800 * 1000);
    assert_eq!(threshold_ms(Some("120")), MIN_SILENCE_SECONDS * 1000);
    assert_eq!(threshold_ms(Some("300")), MIN_SILENCE_SECONDS * 1000);
    assert_eq!(threshold_ms(Some("900")), MIN_SILENCE_SECONDS * 1000);
    assert_eq!(threshold_ms(Some("1200")), 1200 * 1000);
    assert_eq!(threshold_ms(Some("1800")), 1800 * 1000);
    assert_eq!(threshold_ms(Some("18446744073709552")), u64::MAX);
}

#[test]
fn an_owned_sortie_is_continued_only_while_no_cron_slot_is_live_or_unknown() {
    let board = json!({"actor":"cron","journal":{"tasks":[
            {"id":"r","state":{"phase":"running"},"current_sortie":"s","sorties":[{"id":"s","owner":"cron"}]}
        ]},"threads":[{"id":"tr","target":{"kind":"task","id":"r"},"session":"cron"}],"comments":[]});
    let recovery = |live, unknown| super::super::cron_recovery::Recovery {
        released: Vec::new(),
        held: Vec::new(),
        live,
        unknown,
        pending: 0,
    };
    assert_eq!(
        continuable(&recovery(0, 0), &board),
        [(
            "r".to_owned(),
            "s".to_owned(),
            super::super::super::report_commit::handoff_branch("cron", "r")
        )]
    );
    assert!(continuable(&recovery(1, 0), &board).is_empty());
    assert!(continuable(&recovery(0, 1), &board).is_empty());
}

#[test]
fn a_turn_behind_a_live_or_unknown_slot_is_told_to_take_only_ready_work() {
    let tasks = ["ready-one".to_owned()];
    let turn = |quiet| {
        prompt(&Turn {
            ac: Path::new("/bin/ac"),
            endpoint: "http://endpoint",
            key: Path::new("/key"),
            scratch: "/scratch",
            stopped: &[],
            quiet,
            tasks: &tasks,
        })
    };
    let unsettled = "continue none this turn and take only a ready task";
    assert!(turn(false).contains(unsettled));
    assert!(!turn(true).contains(unsettled));
    assert!(turn(false).contains("ready-one"));
    assert!(!turn(false).contains("continue one that stopped"));
    assert!(turn(true).contains("continue one that stopped"));
}

#[test]
fn only_ready_tasks_wake_a_member() {
    let board = json!({"journal": {"tasks": [
        {"id": "a", "state": {"phase": "reported"}},
        {"id": "b", "state": {"phase": "ready"}},
        {"id": "c", "state": {"phase": "running"}},
        {"id": "d", "state": {"phase": "ready"}},
    ]}});
    assert_eq!(ready(&board), ["b", "d"]);
    assert!(ready(&json!({"journal": {"tasks": []}})).is_empty());
}

#[test]
fn the_cursor_rotates_past_a_cli_that_is_absent_or_unsupported() {
    let (first, second) = (ac_agents::worker::TURNS[0].0, ac_agents::worker::TURNS[1].0);
    let all = [first, "unsupported", second];
    let here = |cli: &str| cli != first;
    assert_eq!(choose(&all, 0, &here), Some((2, second)));
    assert_eq!(choose(&all, 1, &here), Some((2, second)));
    assert_eq!(choose(&all, 0, &|_| true), Some((0, first)));
    assert_eq!(choose(&all, 1, &|_| true), Some((2, second)));
    assert_eq!(choose(&all, 0, &|_| false), None);
}

#[test]
fn a_turn_is_one_process_with_the_line_as_its_last_argument() {
    let name = ac_agents::worker::TURNS[0].0;
    let argv = argv(name, "LINE").unwrap();
    assert_eq!(argv.last().unwrap(), "LINE");
    assert_eq!(argv[0], name);
    assert!(super::argv("unsupported", "LINE").is_none());
}

#[test]
fn a_turn_ends_with_its_process_and_nothing_it_started_outlives_it() {
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("log");
    let late = dir.path().join("late");
    let mut command = Command::new("awk");
    command
        .arg("-v")
        .arg(format!("late={}", late.display()))
        .arg("BEGIN { print \"done\"; system(\"(sleep 2; echo x > \" late \") &\"); exit 3 }");
    let began = Instant::now();
    let ended = run_bounded(command, &log, &limits(20, 20), || ()).unwrap();
    assert_eq!(ended, Ended::Exit(Some(3)));
    assert!(began.elapsed() < Duration::from_secs(2));
    assert_eq!(fs::read_to_string(&log).unwrap(), "done\n");
    std::thread::sleep(Duration::from_secs(3));
    assert!(!late.exists(), "a child of the turn survived it");
}

#[test]
fn a_silent_or_endless_turn_is_stopped() {
    let dir = tempfile::tempdir().unwrap();
    let mut silent = Command::new("sleep");
    silent.arg("30");
    let ended = run_bounded(silent, &dir.path().join("a"), &limits(20, 1), || ()).unwrap();
    assert_eq!(ended, Ended::Stalled);
    let mut chatty = Command::new("awk");
    chatty.arg("BEGIN { while (1) { print \"x\"; system(\"sleep 0.1\") } }");
    let ended = run_bounded(chatty, &dir.path().join("b"), &limits(1, 5), || ()).unwrap();
    assert_eq!(ended, Ended::Wall);
}
