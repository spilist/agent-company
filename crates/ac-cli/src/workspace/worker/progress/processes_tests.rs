use super::super::tests::{MIN, sample};
use super::super::{Kind, State};
use super::*;
use crate::workspace::worker::generated::Progress;

fn ran(parent: i32, own: u64, waited: u64) -> Usage {
    Usage {
        parent,
        own,
        waited,
        ..Usage::default()
    }
}

fn listed(cpu: &[(i32, Usage)]) -> Evidence {
    Evidence {
        cpu: cpu.iter().map(|&(pid, u)| ((pid, 1), u)).collect(),
        ..sample(10, "a", &[])
    }
}

fn begun(cpu: &[(i32, Usage)]) -> State {
    let mut state = State::begin("1.1");
    assert!(state.fold(&listed(cpu), MIN));
    assert!(state.fold(&listed(cpu), 2 * MIN));
    state
}

#[test]
fn a_silent_shell_running_short_processes_works_until_they_stop() {
    for every in [1, 5] {
        let mut state = State::begin("1.1");
        for minute in (0..=30).step_by(every) {
            let shell = ran(5, 2, 30 * minute);
            assert!(state.fold(&listed(&[(7, shell)]), (10 + minute) * MIN));
        }
        assert_eq!(
            (
                state.kinds.clone(),
                state.advanced_at,
                state.class(40 * MIN)
            ),
            (vec![Kind::Cpu], 40 * MIN, Progress::Running),
            "every child ended between samples, seen each {every} minutes"
        );
        for minute in (0..=20).step_by(every).skip(1) {
            let shell = ran(5, 2, 900);
            assert!(state.fold(&listed(&[(7, shell)]), (40 + minute) * MIN));
        }
        assert_eq!(
            (state.advanced_at, state.class(60 * MIN)),
            (40 * MIN, Progress::Candidate)
        );
    }
}

#[test]
fn a_child_seen_alive_brings_nothing_new_when_it_is_waited_for() {
    let mut state = begun(&[(7, ran(5, 0, 0)), (8, ran(7, 0, 0)), (9, ran(8, 0, 0))]);
    let busy = [(7, ran(5, 0, 0)), (8, ran(7, 10, 0)), (9, ran(8, 400, 0))];
    assert!(state.fold(&listed(&busy), 3 * MIN));
    assert_eq!(state.advanced_at, 3 * MIN);
    for minute in 4..15 {
        assert!(state.fold(&listed(&busy), minute * MIN));
    }
    for minute in 15..=23 {
        assert!(state.fold(&listed(&[(7, ran(5, 0, 412))]), minute * MIN));
    }
    assert_eq!(
        (state.advanced_at, state.class(23 * MIN)),
        (3 * MIN, Progress::Candidate),
        "child and grandchild ended together after an idle spell"
    );
}

#[test]
fn a_child_whose_end_is_seen_in_steps_is_still_counted_once() {
    let shell = |waited| (7, ran(5, 0, waited));
    let zombie = Usage {
        ended: true,
        ..ran(7, 5_000, 0)
    };
    for (what, between) in [
        ("a zombie", listed(&[shell(0), (8, zombie)])),
        ("read after its parent", listed(&[shell(0)])),
        (
            "lost in a failed listing",
            Evidence {
                readable: false,
                ..listed(&[shell(0)])
            },
        ),
    ] {
        let mut state = begun(&[shell(0), (8, ran(7, 5_000, 0))]);
        assert!(state.fold(&between, 10 * MIN));
        assert!(state.fold(&listed(&[shell(5_001)]), 11 * MIN));
        assert_eq!((state.kinds.len(), state.advanced_at), (0, 1_000), "{what}");
        assert!(state.fold(&listed(&[shell(5_200)]), 12 * MIN));
        assert_eq!(state.advanced_at, 12 * MIN, "{what}: later work counts");
    }
}

#[test]
fn failed_listings_keep_only_the_ended_children_with_time_left_to_take_off() {
    let mut state = begun(&[(7, ran(5, 0, 0)), (8, ran(7, 0, 0)), (9, ran(7, 40, 0))]);
    for minute in 3..=30 {
        let brief = (100 + i32::try_from(minute).unwrap(), ran(7, 0, 0));
        let failed = Evidence {
            readable: false,
            ..listed(&[(7, ran(5, 0, 0)), brief])
        };
        assert!(state.fold(&failed, minute * MIN));
    }
    let held: Vec<i32> = state.cpu.iter().map(|row| row.0).collect();
    assert_eq!(held, [7, 9, 130]);
}

#[test]
fn an_unwaited_child_hides_later_work_at_most_once() {
    let mut state = begun(&[(7, ran(5, 0, 0)), (8, ran(7, 0, 0))]);
    let work = [(7, ran(5, 0, 0)), (8, ran(7, 300, 0))];
    assert!(state.fold(&listed(&work), 3 * MIN));
    for minute in 4..=30 {
        let shell = ran(5, 0, 30 * (minute - 3));
        assert!(state.fold(&listed(&[(7, shell)]), minute * MIN));
    }
    assert_eq!(state.advanced_at, 30 * MIN);
    let mut lone = begun(&[(8, ran(1, 0, 0))]);
    assert!(lone.fold(&listed(&[(8, ran(1, 300, 0))]), 3 * MIN));
    assert!(lone.fold(&listed(&[]), 4 * MIN));
    assert_eq!(lone.advanced_at, 3 * MIN, "one init takes in is just gone");
}

#[test]
fn an_agents_commands_count_and_its_own_ticks_never_do() {
    let agent = |parent, own, waited| Usage {
        agent: true,
        ..ran(parent, own, waited)
    };
    let mut state = begun(&[(6, agent(5, 0, 0)), (7, agent(6, 50_000, 0))]);
    assert!(!state.alive);
    let thinking = [(6, agent(5, 0, 0)), (7, agent(6, 60_000, 0))];
    assert!(state.fold(&listed(&thinking), 3 * MIN));
    assert!(state.kinds.is_empty());
    let commands = [(6, agent(5, 0, 0)), (7, agent(6, 60_000, 150))];
    assert!(state.fold(&listed(&commands), 4 * MIN));
    assert_eq!(state.advanced_at, 4 * MIN);
    assert!(state.fold(&listed(&[(6, agent(5, 0, 60_160))]), 15 * MIN));
    assert_eq!(
        state.advanced_at,
        4 * MIN,
        "nor when its wrapper waits for it"
    );
}

#[test]
fn a_stat_line_with_spaces_in_its_name_parses_and_a_zombie_has_ended() {
    let line = "42 (a b) S 7 42 42 0 -1 0 0 0 0 0 30 12 5 6 20 0 1 0 999 0 0";
    let p = parse_stat(42, line).unwrap();
    assert_eq!((p.parent, p.ticks, p.waited, p.start), (7, 42, 11, 999));
    assert!(!p.ended && parse_stat(42, &line.replace(") S", ") Z")).unwrap().ended);
    assert!(parse_stat(42, &line.replace(") S", ") X")).is_none());
}

#[test]
fn a_zombie_belongs_with_its_parent_but_keeps_nothing_alive() {
    let of = |pid, parent, cwd: Option<&str>| Process {
        pid,
        parent,
        start: 1,
        ticks: 100,
        waited: 0,
        cwd: cwd.map(PathBuf::from),
        ended: cwd.is_none(),
    };
    let processes = Processes {
        list: vec![
            of(20, 1, Some("/slot/tree")),
            of(21, 20, None),
            of(31, 30, None),
            of(10, 1, Some("/")),
            of(11, 10, None),
        ],
        readable: true,
        complete: true,
    };
    let tree = Path::new("/slot/tree");
    let usage = processes.usage(tree, Some(10), &[]);
    let pids: Vec<i32> = usage.keys().map(|id| id.0).collect();
    assert_eq!(pids, [11, 20, 21]);
    assert!(
        processes.complete_for(tree, Some(10), &[]),
        "a zombie has no place to read"
    );
    let mut state = State::begin("1.1");
    let only = Evidence {
        cpu: usage.into_iter().filter(|(id, _)| id.0 == 21).collect(),
        ..sample(10, "a", &[])
    };
    assert!(state.fold(&only, MIN));
    assert!(!state.alive);
}

#[cfg(target_os = "linux")]
fn helper(role: &str) -> std::process::Command {
    let mut command = std::process::Command::new(std::env::current_exe().unwrap());
    let name = concat!(module_path!(), "::waiting_helper");
    let name = name.split_once("::").unwrap().1;
    command.args([name, "--exact", "--nocapture"]);
    command.env("AC_TEST_WAITING_ROLE", role);
    command
}

#[cfg(target_os = "linux")]
#[test]
fn waiting_helper() {
    let role = std::env::var("AC_TEST_WAITING_ROLE");
    if role.as_deref() == Ok("busy") {
        let ticks = || {
            let stat = fs::read_to_string("/proc/self/stat").unwrap();
            parse_stat(0, &stat).unwrap().ticks
        };
        while ticks() < 3 {}
    } else if role.is_ok() {
        for _ in 0..5 {
            let ran = helper("busy").stdout(std::process::Stdio::null()).status();
            assert!(ran.unwrap().success());
        }
        println!("all waited for");
        std::io::stdin().read_line(&mut String::new()).unwrap();
    }
}

#[cfg(target_os = "linux")]
#[test]
fn the_kernel_hands_ended_childrens_time_to_the_process_that_waited() {
    use std::io::{BufRead, BufReader};
    let dir = tempfile::tempdir().unwrap();
    let tree = dir.path().canonicalize().unwrap();
    let mut parent = helper("parent")
        .current_dir(&tree)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let said = BufReader::new(parent.stdout.take().unwrap());
    let mut said = said.lines().map_while(std::result::Result::ok);
    assert!(said.any(|line| line.ends_with("all waited for")));
    let usage = Processes::read().usage(&tree, None, &[]);
    drop(parent.stdin.take());
    assert!(parent.wait().unwrap().success());
    let id = i32::try_from(parent.id()).unwrap();
    let pids: Vec<i32> = usage.keys().map(|id| id.0).collect();
    assert_eq!(pids, [id], "no child is left to sample");
    assert!(usage.values().all(|u| u.waited >= 15), "{usage:?}");
}
