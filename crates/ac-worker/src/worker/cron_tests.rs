use super::*;

#[test]
fn first_saved_report_spends_only_handed_messages_even_if_the_cli_fails() {
    let dir = tempfile::tempdir().unwrap();
    let mut handed = Stopped {
        task: "task".into(),
        sortie: "sortie".into(),
        handoff: "branch".into(),
        fresh: false,
        unread: vec!["old".into()],
        report: Some(Value::Null),
        continues: None,
    };
    let board = json!({"actor":"worker","journal":{"tasks":[
        {"id":"task","current_sortie":"sortie","latest_report":"first"}
    ]}});
    assert!(saved_new_report(&board, "worker", &handed));
    handed.offers(dir.path(), Some(|_| OFFERS)).unwrap();
    assert!(!handed.offers(dir.path(), None).unwrap());
    handed.unread.push("new".into());
    assert!(handed.offers(dir.path(), None).unwrap());
    handed.report = None;
    assert!(!saved_new_report(&board, "worker", &handed));
    handed.report = Some(json!(""));
    assert!(!saved_new_report(&board, "worker", &handed));
    handed.report = Some(json!("first"));
    assert!(!saved_new_report(&board, "worker", &handed));
    handed.report = Some(Value::Null);
    assert!(!saved_new_report(&board, "other", &handed));
    let mut wrong_sortie = board.clone();
    wrong_sortie["journal"]["tasks"][0]["current_sortie"] = json!("other");
    assert!(!saved_new_report(&wrong_sortie, "worker", &handed));
    let mut missing = board.clone();
    missing["journal"]["tasks"][0]
        .as_object_mut()
        .unwrap()
        .remove("latest_report");
    assert!(!saved_new_report(&missing, "worker", &handed));
}

fn limits(wall: u64, stall: u64) -> Limits {
    Limits {
        wall: Duration::from_secs(wall),
        stall: Duration::from_secs(stall),
    }
}

#[test]
fn the_installed_unit_gives_the_wake_its_slot_count_and_runs_this_command() {
    let unit = include_str!("../../../../deploy/agent-company-member@.service");
    for setting in [
        "Environment=AC_SLOT_COUNT=16",
        "Environment=AC_OVERLORD=http://127.0.0.1:7378",
    ] {
        assert!(unit.lines().any(|line| line == setting), "{setting}");
    }
    assert!(unit.contains(" worker cron "));
    let timer = include_str!("../../../../deploy/agent-company-member@.timer");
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
    ]},"threads":[{"id":"r","target":{"kind":"task","id":"r"},"session":"cron"}],"comments":[]});
    let mut recovery = Recovery::default();
    let free = continuable(&recovery, &board);
    assert_eq!(free[0].handoff, super::super::handoff_branch("cron", "r"));
    recovery.covers.push(Cover::default());
    assert!(continuable(&recovery, &board).is_empty());
    recovery.covers.clear();
    recovery.unknown = 1;
    assert!(continuable(&recovery, &board).is_empty());
}

#[test]
fn the_cursor_rotates_stopped_work_even_with_one_cli() {
    let stopped = ["a", "b", "c"];
    for (cursor, expected) in stopped.iter().cycle().take(6).enumerate() {
        assert_eq!(at_cursor(&stopped, cursor, false), Some(expected));
    }
    assert_eq!(at_cursor::<&str>(&[], 3, false), None);
    assert_eq!(at_cursor(&stopped, 3, true), None);
    assert_eq!(at_cursor(&stopped, 4, true), Some(&"a"));
}

#[test]
fn the_cursor_rotates_past_a_cli_that_is_absent_or_unsupported() {
    let (first, second) = (
        ac_agents::worker::TURNS[0].name,
        ac_agents::worker::TURNS[1].name,
    );
    let all = [first, "unsupported", second];
    let here = |cli: &str| cli != first;
    assert_eq!(choose(&all, 0, here), Some((2, second)));
    assert_eq!(choose(&all, 1, here), Some((2, second)));
    assert_eq!(choose(&all, 0, |_| true), Some((0, first)));
    assert_eq!(choose(&all, 1, |_| true), Some((2, second)));
    assert_eq!(choose(&all, 0, |_| false), None);
}

#[test]
fn a_turn_is_one_process_with_the_line_at_its_configured_place() {
    use crate::worker::rotation_generated::{Allowance, Switch};
    for turn in ac_agents::worker::TURNS {
        let admitted = crate::worker::admission::admit(
            turn.name,
            Switch::On,
            &["m".into()],
            &[Allowance::Left],
        )
        .unwrap();
        let argv = argv(&admitted, "LINE").unwrap();
        assert_eq!(argv[0], turn.name);
        match turn.prompt_flag {
            Some(flag) => assert_eq!(&argv[1..3], [flag, "LINE"]),
            None => assert_eq!(argv.last().unwrap(), "LINE"),
        }
        assert!(argv.windows(2).any(|pair| pair == ["--model", "m"]));
    }
    let unsupported = crate::worker::admission::admit(
        "unsupported",
        Switch::On,
        &["m".into()],
        &[Allowance::Left],
    )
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
    let tree = log.with_file_name("repo");
    crate::test_child::repository(log.parent().unwrap());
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

fn silence(command: &str, wall: u64) -> Ended {
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("log");
    let mut args = command.split_whitespace();
    let mut child = Command::new(args.next().unwrap());
    child.args(args);
    run_bounded(
        child,
        &log,
        &limits(wall, 1),
        || (),
        evidence_stop(&log, 1000),
    )
    .unwrap()
}

#[test]
fn a_silent_agent_with_nothing_of_its_own_running_is_stopped() {
    let began = Instant::now();
    let (wall, expected) = if cfg!(target_os = "linux") {
        (20, Ended::Stalled)
    } else {
        (4, Ended::Wall)
    };
    assert_eq!(silence("sleep 30", wall), expected);
    assert!(began.elapsed() < Duration::from_secs(10));
}

#[test]
fn a_waiting_process_below_a_silent_agent_is_left_to_the_wall_bound() {
    let waiting = if cfg!(target_os = "linux") {
        "timeout --foreground 30 timeout --foreground 30 sleep 30"
    } else {
        "sleep 30"
    };
    assert_eq!(
        silence(waiting, 4),
        Ended::Wall,
        "silence alone never stops a turn with a live process"
    );
}

#[test]
fn the_stall_check_of_a_real_turn_stops_a_silent_one() {
    crate::test_child::in_a_child(|root| {
        crate::test_child::repository(root);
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
        let now = now_ms();
        let first = check(launcher, now);
        let second = check(launcher, now + 61_000);
        silent.kill().unwrap();
        silent.wait().unwrap();
        assert_eq!(
            (first, second),
            (false, cfg!(target_os = "linux")),
            "only a readable quiet process sample permits a stall stop"
        );
    });
}

#[test]
fn a_typed_limit_pauses_only_its_own_allowance_group() {
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("turn.log");
    let refused = json!({"type":"rate_limit_event","rate_limit_info":{"status":"rejected","resetsAt":u32::MAX}});
    fs::write(&log, format!("{refused}\n")).unwrap();
    use super::super::cron_limit::{limited, record};
    let until = record(dir.path(), "agy", Some("claude-x"), &log).unwrap();
    let paused = |model, at| limited(dir.path(), "agy", Some(model), at);
    assert!(paused("claude-x", until - 1));
    assert!(!paused("gemini-x", until - 1));
    assert!(!paused("claude-x", until));
    use crate::worker::{
        admission::{admit, apply_pauses},
        rotation_generated::{Allowance, Switch},
    };
    let models = ["claude-x".to_owned(), "gemini-x".to_owned()];
    let mut left = [Allowance::Left; 2];
    apply_pauses(&models, &mut left, |model| {
        limited(dir.path(), "agy", model, until - 1)
    });
    assert_eq!(
        admit("agy", Switch::On, &models, &left).unwrap().model(),
        Some("gemini-x")
    );
    let candidates = ["agy", "claude"];
    let usable = |cli: &str| !limited(dir.path(), cli, Some("claude-x"), until - 1);
    assert_eq!(choose(&candidates, 0, usable), Some((1, "claude")));
    assert_eq!(choose(&candidates[..1], 0, usable), None);
    let end = record(dir.path(), "claude", Some("sonnet"), &log).unwrap();
    assert!(limited(dir.path(), "claude", Some("opus"), end - 1));
}
