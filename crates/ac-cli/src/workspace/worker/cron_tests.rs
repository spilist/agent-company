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
    assert!(
        unit.lines()
            .any(|line| line == "Environment=AC_OVERLORD=http://127.0.0.1:7378")
    );
    let timer = include_str!("../../../../../deploy/agent-company-member@.timer");
    assert!(
        timer
            .lines()
            .any(|line| line == "Unit=agent-company-member@%i.service")
    );
}

#[test]
fn an_owned_sortie_is_continued_unless_a_live_or_unknown_slot_may_be_on_it() {
    use super::super::cron_recovery::{Cover, Recovery};
    let board = json!({"actor":"cron","journal":{"tasks":[
        {"id":"r","state":{"phase":"running"},"current_sortie":"s","sorties":[{"id":"s","owner":"cron"}]}
    ]},"threads":[{"id":"tr","target":{"kind":"task","id":"r"},"session":"cron"}],"comments":[]});
    let recovery = |covers| Recovery {
        released: Vec::new(),
        held: Vec::new(),
        live: 0,
        unknown: 0,
        pending: 0,
        covers,
    };
    let free = continuable(&recovery(Vec::new()), &board);
    assert_eq!(
        free[0].handoff,
        super::super::super::report_commit::handoff_branch("cron", "r")
    );
    for unknown in [false, true] {
        let cover = Cover {
            unknown,
            ..Cover::default()
        };
        assert!(continuable(&recovery(vec![cover]), &board).is_empty());
    }
}

#[test]
fn a_turn_continues_only_the_one_stopped_task_it_was_handed() {
    let tasks = ["ready-one (goal, ac)".to_owned()];
    let not_now = ["held-one (thread_held)".to_owned()];
    let stopped = ["a", "b"].map(|id| Stopped {
        task: id.to_owned(),
        sortie: format!("s-{id}"),
        handoff: format!("h-{id}"),
        fresh: false,
        unread: vec![],
        report: None,
        continues: Some("c1".to_owned()),
    });
    let turn = |stopped| {
        prompt(&Turn {
            ac: Path::new("/bin/ac"),
            endpoint: "http://endpoint",
            key: Path::new("/key"),
            scratch: "/scratch",
            stopped,
            tasks: &tasks,
            not_now: &not_now,
        })
    };
    let handed = turn(stopped.first());
    assert!(handed.contains("continue the stopped task a with its existing sortie s-a"));
    assert!(!handed.contains("s-b"));
    assert!(handed.contains("from its saved commit c1: git fetch, then use the tip of its handoff branch h-a only if `git merge-base --is-ancestor c1 origin/h-a` succeeds, else check out c1"));
    let none = turn(None);
    assert!(none.contains("Take only a ready task."));
    assert!(!none.contains("continue one that stopped"));
    assert!(none.contains("acknowledge each incoming current digest before"));
    for said in [handed, none] {
        assert!(said.contains("Leave every other running or waiting task alone"));
        assert!(said.contains("ready-one (goal, ac)"));
        assert!(said.contains("do not take: held-one (thread_held)"));
        assert!(said.contains("/bin/ac workspace select http://endpoint /key"));
    }
    let next = |last| next_stopped(&stopped, last).map(|s| s.task.as_str());
    assert_eq!(next(""), Some("a"));
    assert_eq!(next("a"), Some("b"));
    assert_eq!(next("b"), Some("a"));
    assert_eq!(next_stopped(&[], "a"), None);
}

#[test]
fn the_cursor_rotates_past_a_cli_that_is_absent_or_unsupported() {
    let (first, second) = (
        ac_agents::worker::TURNS[0].name,
        ac_agents::worker::TURNS[1].name,
    );
    let all = [first, "unsupported", second];
    let here = |cli: &str| cli != first;
    assert_eq!(choose(&all, 0, &here), Some((2, second)));
    assert_eq!(choose(&all, 1, &here), Some((2, second)));
    assert_eq!(choose(&all, 0, &|_| true), Some((0, first)));
    assert_eq!(choose(&all, 1, &|_| true), Some((2, second)));
    assert_eq!(choose(&all, 0, &|_| false), None);
}

#[test]
fn a_turn_is_one_process_with_the_line_at_its_configured_place() {
    use super::rotation_generated::{Allowance, Switch};
    for turn in ac_agents::worker::TURNS {
        let admitted =
            super::admission::admit(turn.name, Switch::On, &["m".into()], &[Allowance::Left])
                .unwrap();
        let argv = argv(&admitted, "LINE").unwrap();
        assert_eq!(argv[0], turn.name);
        match turn.prompt_flag {
            Some(flag) => assert_eq!(&argv[1..3], [flag, "LINE"]),
            None => assert_eq!(argv.last().unwrap(), "LINE"),
        }
        assert!(argv.windows(2).any(|pair| pair == ["--model", "m"]));
    }
    let unsupported =
        super::admission::admit("unsupported", Switch::On, &["m".into()], &[Allowance::Left])
            .unwrap();
    assert!(super::argv(&unsupported, "LINE").is_none());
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

#[test]
fn stall_helper() {
    let Some(root) = std::env::var_os("AC_STALL_TEST_ROOT") else {
        return;
    };
    let root = PathBuf::from(root);
    let claim = crate::slots::claim(&root.join("repo"), "cron2-t:claude", "HEAD").unwrap();
    let log = root.join("log");
    fs::write(&log, "").unwrap();
    let mut silent = Command::new("sleep").arg("30").spawn().unwrap();
    let launcher = i32::try_from(silent.id()).unwrap();
    let mut check = stall_check(
        claim["token"].as_str().unwrap().to_owned(),
        PathBuf::from(claim["tree"].as_str().unwrap()),
        root.join("record"),
        log,
        1000,
    );
    let now = u64::try_from(std::time::UNIX_EPOCH.elapsed().unwrap().as_millis()).unwrap();
    let first = check(launcher, now);
    let second = check(launcher, now + 61_000);
    silent.kill().unwrap();
    silent.wait().unwrap();
    assert_eq!(
        (first, second),
        (false, true),
        "a baseline stops nothing and a second quiet sample does"
    );
}

#[test]
fn the_stall_check_of_a_real_turn_stops_a_silent_one() {
    let dir = tempfile::tempdir().unwrap();
    let repo = dir.path().join("repo");
    fs::create_dir(&repo).unwrap();
    for args in [
        &["init", "-q"][..],
        &[
            "-c",
            "user.name=T",
            "-c",
            "user.email=fixture",
            "commit",
            "-q",
            "--allow-empty",
            "-m",
            "init",
        ][..],
    ] {
        let status = Command::new("git").arg("-C").arg(&repo).args(args).status();
        assert!(status.unwrap().success());
    }
    let output = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "workspace::worker::cron::tests::stall_helper",
            "--nocapture",
        ])
        .env("AC_STALL_TEST_ROOT", dir.path())
        .env("AC_SLOTS", dir.path().join("slots"))
        .env("AC_SLOT_COUNT", "1")
        .output()
        .unwrap();
    assert!(
        output.status.success() && String::from_utf8_lossy(&output.stdout).contains("1 passed"),
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn agy_cron_limit_pauses_only_the_refused_allowance_group() {
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("turn.log");
    let refused = json!({"type":"rate_limit_event","rate_limit_info":{"status":"rejected","resetsAt":u32::MAX}});
    fs::write(&log, format!("{refused}\n")).unwrap();
    let until =
        super::super::cron_limit::record(dir.path(), "agy", Some("claude-sonnet-5-5-high"), &log)
            .unwrap();
    let now = until - 1;
    assert!(super::super::cron_limit::limited(
        dir.path(),
        "agy",
        Some("claude-opus-5-5-high"),
        now
    ));
    assert!(!super::super::cron_limit::limited(
        dir.path(),
        "agy",
        Some("gemini-helium-high"),
        now
    ));
    assert!(!super::super::cron_limit::limited(
        dir.path(),
        "agy",
        Some("claude-sonnet-5-5-high"),
        until
    ));
    let claude =
        super::super::cron_limit::record(dir.path(), "claude", Some("sonnet"), &log).unwrap();
    assert!(super::super::cron_limit::limited(
        dir.path(),
        "claude",
        Some("opus"),
        claude - 1
    ));
    let paused =
        |model: Option<&str>| super::super::cron_limit::limited(dir.path(), "agy", model, now);
    let mut allowances = vec![
        super::rotation_generated::Allowance::Left,
        super::rotation_generated::Allowance::Left,
    ];
    let models = vec![
        "claude-sonnet-5-5-high".to_owned(),
        "gemini-helium-high".to_owned(),
    ];
    super::super::admission::apply_pauses(&models, &mut allowances, paused);
    let admitted = super::super::admission::admit(
        "agy",
        super::rotation_generated::Switch::On,
        &models,
        &allowances,
    )
    .unwrap();
    assert_eq!(admitted.model(), Some("gemini-helium-high"));
}
