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
    let ended = run_bounded(command, &log, &limits(20, 20), || (), |_, _| false).unwrap();
    assert_eq!(ended, Ended::Exit(Some(3)));
    assert!(began.elapsed() < Duration::from_secs(2));
    assert_eq!(fs::read_to_string(&log).unwrap(), "done\n");
    std::thread::sleep(Duration::from_secs(3));
    assert!(!late.exists(), "a child of the turn survived it");
}

fn evidence_stop(log: &Path, bound_ms: u64) -> impl FnMut(i32, u64) -> bool + use<> {
    let log = log.to_owned();
    let tree = log.with_extension("tree");
    let git = |args: &[&str]| {
        let status = Command::new("git")
            .args(["-c", "user.name=t", "-c", "user.email=t@t"])
            .arg("-C")
            .arg(&tree)
            .args(args)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        assert!(status.unwrap().success());
    };
    fs::create_dir_all(&tree).unwrap();
    git(&["init", "-q"]);
    git(&["commit", "-q", "--allow-empty", "-m", "base"]);
    let mut state = super::super::progress::State::begin("test");
    move |launcher, now| {
        let processes = super::super::progress::Processes::read();
        let claim = super::super::progress::Claim {
            token: "test",
            tree: &tree,
            record: log.with_extension("record"),
            launcher: Some(launcher),
            excluded: Vec::new(),
            log: Some(log.clone()),
            turn: None,
            started: None,
            sortie: None,
        };
        let sample = super::super::progress::evidence(&processes, &claim);
        state.fold(&sample, now);
        state.stop(now, bound_ms)
    }
}

#[test]
fn a_silent_agent_with_nothing_of_its_own_running_is_stopped() {
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("a");
    let mut silent = Command::new("sleep");
    silent.arg("30");
    let began = Instant::now();
    let ended = run_bounded(
        silent,
        &log,
        &limits(20, 1),
        || (),
        evidence_stop(&log, 1000),
    )
    .unwrap();
    assert_eq!(ended, Ended::Stalled);
    assert!(began.elapsed() < Duration::from_secs(10));
}

#[test]
fn a_busy_process_below_a_silent_agent_is_never_stopped_as_stalled() {
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("busy");
    let mut busy = Command::new("timeout");
    busy.args([
        "--foreground",
        "30",
        "timeout",
        "--foreground",
        "30",
        "sha256sum",
        "/dev/zero",
    ]);
    let ended = run_bounded(busy, &log, &limits(4, 1), || (), evidence_stop(&log, 1000)).unwrap();
    assert_eq!(
        ended,
        Ended::Wall,
        "a silent log with working children is not a stall"
    );
}

#[test]
fn a_waiting_process_below_a_silent_agent_is_left_to_the_wall_bound() {
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("wait");
    let mut waiting = Command::new("timeout");
    waiting.args([
        "--foreground",
        "30",
        "timeout",
        "--foreground",
        "30",
        "sleep",
        "30",
    ]);
    let ended = run_bounded(
        waiting,
        &log,
        &limits(4, 1),
        || (),
        evidence_stop(&log, 1000),
    )
    .unwrap();
    assert_eq!(
        ended,
        Ended::Wall,
        "silence alone never stops a turn with a live process"
    );
}

#[test]
fn an_endless_turn_meets_the_wall_bound() {
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("b");
    let mut chatty = Command::new("awk");
    chatty.arg("BEGIN { while (1) { print \"x\"; system(\"sleep 0.1\") } }");
    let ended = run_bounded(
        chatty,
        &log,
        &limits(1, 5),
        || (),
        evidence_stop(&log, 5000),
    )
    .unwrap();
    assert_eq!(ended, Ended::Wall);
}
