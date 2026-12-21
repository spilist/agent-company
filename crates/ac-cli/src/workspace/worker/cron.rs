use super::cron_recovery::Disposition;
use super::*;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const LINE: &str = "Use the member skill (.agents/skills/member/SKILL.md in this checkout) to advance the team along its goals: no task is assigned, so read the board, take one ready task (or continue one that stopped), carry it to a report or a wait, then end your turn. If a take is refused because another member took it first, take another.";

pub(super) struct Limits {
    pub wall: Duration,
    pub stall: Duration,
}

pub(super) fn ready(board: &Value) -> Vec<String> {
    board["journal"]["tasks"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|task| task["state"]["phase"] == "ready")
        .filter_map(|task| task["id"].as_str().map(str::to_owned))
        .collect()
}

pub(super) fn argv(cli: &str, prompt: &str) -> Option<Vec<String>> {
    let mut argv: Vec<String> = ac_agents::worker::turn(cli)?
        .iter()
        .map(|word| (*word).to_owned())
        .collect();
    argv.push(prompt.to_owned());
    Some(argv)
}

fn on_path(program: &str) -> bool {
    std::env::var_os("PATH")
        .is_some_and(|path| std::env::split_paths(&path).any(|dir| dir.join(program).is_file()))
}

fn choose<'a>(
    clis: &[&'a str],
    cursor: usize,
    present: &dyn Fn(&str) -> bool,
) -> Option<(usize, &'a str)> {
    (0..clis.len())
        .map(|step| (cursor + step) % clis.len())
        .find(|&index| argv(clis[index], "").is_some() && present(clis[index]))
        .map(|index| (index, clis[index]))
}

#[derive(Debug, PartialEq)]
pub(super) enum Ended {
    Exit(Option<i32>),
    Wall,
    Stalled,
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

pub(super) fn run_bounded(
    mut command: Command,
    log: &Path,
    limits: &Limits,
    started: impl FnOnce(),
    mut stop: impl FnMut(i32, u64) -> bool,
) -> Result<Ended> {
    use std::os::unix::fs::OpenOptionsExt;
    use std::os::unix::process::CommandExt;
    let out = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(log)?;
    let mut child = command
        .stdin(Stdio::null())
        .stdout(out.try_clone()?)
        .stderr(out)
        .process_group(0)
        .spawn()?;
    started();
    let began = Instant::now();
    let launcher = i32::try_from(child.id()).unwrap_or(0);
    let group = rustix::process::Pid::from_raw(launcher);
    loop {
        if let Some(status) = child.try_wait()? {
            if let Some(group) = group {
                match rustix::process::kill_process_group(group, rustix::process::Signal::KILL) {
                    Ok(()) | Err(rustix::io::Errno::SRCH) => (),
                    Err(error) => return Err(error.into()),
                }
            }
            return Ok(Ended::Exit(status.code()));
        }
        let ended = if began.elapsed() >= limits.wall {
            Some(Ended::Wall)
        } else if stop(launcher, now_ms()) {
            Some(Ended::Stalled)
        } else {
            None
        };
        if let Some(ended) = ended {
            if let Some(group) = group {
                match rustix::process::kill_process_group(group, rustix::process::Signal::KILL) {
                    Ok(()) | Err(rustix::io::Errno::SRCH) => (),
                    Err(error) => return Err(error.into()),
                }
            }
            child.wait()?;
            return Ok(ended);
        }
        std::thread::sleep(Duration::from_millis(200));
    }
}

pub(super) fn continuable(
    recovery: &super::cron_recovery::Recovery,
    board: &Value,
) -> Vec<(String, String, String)> {
    if !recovery.quiet() {
        return Vec::new();
    }
    let actor = board["actor"].as_str().unwrap_or_default();
    super::cron_work::stopped(board)
        .into_iter()
        .map(|(task, sortie)| {
            let handoff = super::super::report_commit::handoff_branch(actor, &task);
            (task, sortie, handoff)
        })
        .collect()
}

pub(super) struct Turn<'a> {
    pub ac: &'a Path,
    pub endpoint: &'a str,
    pub key: &'a Path,
    pub scratch: &'a str,
    pub stopped: &'a [(String, String, String)],
    pub quiet: bool,
    pub tasks: &'a [String],
}

pub(super) fn prompt(turn: &Turn) -> String {
    let Turn {
        ac,
        endpoint,
        key,
        scratch,
        stopped,
        quiet,
        tasks,
    } = turn;
    let (opening, unsettled) = if *quiet {
        (LINE.to_owned(), "")
    } else {
        (
            LINE.replace(" (or continue one that stopped)", ""),
            " A cron slot on this machine may still be working on a running or waiting task, so continue none this turn and take only a ready task.",
        )
    };
    format!(
        "{opening}\nAC is `{}`, ENDPOINT is `{endpoint}` and KEY is {}. Write all workspace request files and other temporary files in `{scratch}`, not in the checkout. Continue your existing task, sortie and handoff branch first if listed: {stopped:?}.{unsettled} Read its full task conversation and acknowledge each incoming current digest before reporting with that existing sortie; do not take it again. Other members run under your session name at the same time, so commit on and push only your task's handoff branch, which your take receipt names as handoff. Ready now (first {} of {}): {}.",
        ac.display(),
        key.display(),
        tasks.len().min(8),
        tasks.len(),
        tasks.iter().take(8).cloned().collect::<Vec<_>>().join(", ")
    )
}

fn cursor_path(state: &Path) -> std::path::PathBuf {
    state.join("cron-cursor")
}

fn read_cursor(state: &Path) -> usize {
    fs::read_to_string(cursor_path(state))
        .ok()
        .and_then(|text| text.trim().parse().ok())
        .unwrap_or(0)
}

pub(super) fn tick(
    state: &Path,
    endpoint: &str,
    key: &Path,
    repository: &Path,
    clis: &[&str],
    limits: &Limits,
) -> Result<Value> {
    fs::create_dir_all(state)?;
    let mut guard = Some(super::cron_recovery::lock()?);
    if fs::canonicalize(state)?.starts_with(fs::canonicalize(slots::root()?)?) {
        return Err("Cron STATE must be outside the slot root so logs survive release".into());
    }
    let recovery = super::cron_recovery::recover()?;
    let board = client::json_call(endpoint, key, "state", None)?;
    let early = super::cron_work::give_back(endpoint, key, &board);
    let early = match early {
        Ok((_, refused)) => refused,
        Err(error) => vec![error.to_string()],
    };
    let tasks = ready(&board);
    let stopped = continuable(&recovery, &board);
    if tasks.len() + stopped.len() <= recovery.pending {
        return Ok(json!({
            "act": if tasks.is_empty() { "idle" } else { "covered" }, "ready": tasks.len(),
            "live": recovery.live, "unknown": recovery.unknown, "pending": recovery.pending, "recovered": recovery.released, "held": recovery.held,
            "route_return": early,
        }));
    }
    let cursor = read_cursor(state);
    let Some((index, cli)) = choose(clis, cursor, &on_path) else {
        return Ok(
            json!({"act": "no_cli", "ready": tasks.len(), "wanted": clis, "live": recovery.live, "unknown": recovery.unknown, "held": recovery.held, "route_return": early}),
        );
    };
    let ac = std::env::current_exe()?;
    let key = fs::canonicalize(key)?;
    let owner = match super::cron_recovery::owner(cli) {
        Ok(owner) => owner,
        Err(error) => {
            return Ok(json!({
                "act": "unobservable", "ready": tasks.len(), "recovered": recovery.released,
                "live": recovery.live, "unknown": recovery.unknown, "held": recovery.held, "reason": error.to_string(), "route_return": early,
            }));
        }
    };
    let claim = match slots::claim(repository, &owner, "HEAD") {
        Ok(claim) => claim,
        Err(error)
            if error.to_string().starts_with("No work slot is free")
                || error
                    .to_string()
                    .contains("could not be prepared and stays free") =>
        {
            return Ok(json!({
                "act": "no_slot", "ready": tasks.len(), "recovered": recovery.released,
                "live": recovery.live, "unknown": recovery.unknown, "held": recovery.held, "reason": error.to_string(),
            }));
        }
        Err(error) => return Err(error),
    };
    let token = claim["token"]
        .as_str()
        .ok_or("claim has no token")?
        .to_owned();
    let tree = claim["tree"]
        .as_str()
        .ok_or("claim has no tree")?
        .to_owned();
    let scratch = claim["scratch"]
        .as_str()
        .ok_or("claim has no scratch")?
        .to_owned();
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)?
        .as_nanos();
    let log = state.join(format!("turn-{token}-{nonce}.log"));
    super::cron_recovery::starting(Path::new(&tree), &token, &owner, &log)?;
    let binding = super::progress::cron_file(Path::new(&tree), super::progress::CRON_MEMBER)
        .ok_or("Slot tree has no parent")?;
    if let Some((task, sortie, _)) = stopped.first() {
        super::progress::write_binding(&binding, task, sortie)?;
    }
    let _ = fs::write(cursor_path(state), ((index + 1) % clis.len()).to_string());
    let prompt = prompt(&Turn {
        ac: &ac,
        endpoint,
        key: &key,
        scratch: &scratch,
        stopped: &stopped,
        quiet: recovery.quiet(),
        tasks: &tasks,
    });
    let argv = argv(cli, &prompt).ok_or("unsupported CLI")?;
    let mut command = Command::new(&ac);
    command
        .args(["worker", "cron-supervise"])
        .arg(super::cron_recovery::group_file(Path::new(&tree))?)
        .args(&argv)
        .env("AC_CRON_MEMBER", &binding)
        .current_dir(&tree);
    let record = super::progress::cron_file(Path::new(&tree), super::progress::CRON_RECORD)
        .ok_or("Slot tree has no parent")?;
    let bound = u64::try_from(limits.stall.as_millis()).unwrap_or(u64::MAX);
    let group = super::cron_recovery::group_file(Path::new(&tree))?;
    let mut checked = 0;
    let ended = run_bounded(
        command,
        &log,
        limits,
        || {
            let waited = Instant::now();
            while !group.exists() && waited.elapsed() < Duration::from_secs(10) {
                std::thread::sleep(Duration::from_millis(20));
            }
            guard.take();
        },
        |launcher, now| {
            if now < checked + 1000 {
                return false;
            }
            checked = now;
            let claim = super::progress::Claim {
                token: &token,
                tree: Path::new(&tree),
                record: record.clone(),
                launcher: Some(launcher),
                excluded: Vec::new(),
                log: Some(log.clone()),
                turn: None,
                started: None,
                sortie: None,
            };
            super::progress::confirm_stop(
                super::progress::observe(&claim, None, now).ok(),
                || super::progress::observe_now(&claim, now + 1).ok(),
                now + 1,
                bound,
            )
        },
    );
    guard.take();
    let disposition =
        super::cron_recovery::lock().and_then(|_guard| super::cron_recovery::settle(&token));
    let returned = client::json_call(endpoint, &key, "state", None)
        .and_then(|board| super::cron_work::give_back(endpoint, &key, &board));
    Ok(json!({
        "act": "ran", "cli": cli, "ready": tasks.len(), "log": log,
        "live": recovery.live, "unknown": recovery.unknown, "held": recovery.held,
        "routes_returned": returned.as_ref().ok().map(|(count, _)| count),
        "route_return": returned.as_ref().map_or_else(|error| vec![error.to_string()], |(_, refused)| early.iter().chain(refused).cloned().collect()),
        "ended": match &ended { Ok(Ended::Exit(code)) => json!({"exit": code}), Ok(other) => json!(format!("{other:?}")), Err(error) => json!(error.to_string()) },
        "released": matches!(disposition, Ok(Disposition::Released)),
        "release": match disposition {
            Ok(Disposition::Released) => None,
            Ok(Disposition::Live { .. }) => Some("the turn's slot still has a live process".to_owned()),
            Ok(Disposition::Kept(reason)) => Some(reason),
            Ok(Disposition::Unknown(reason)) => Some(format!("the turn's slot state is unknown: {reason}")),
            Err(error) => Some(error.to_string()),
        },
    }))
}

#[cfg(test)]
mod tests {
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
        let ended =
            run_bounded(busy, &log, &limits(4, 1), || (), evidence_stop(&log, 1000)).unwrap();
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
}
