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

pub(super) fn run_bounded(
    mut command: Command,
    log: &Path,
    limits: &Limits,
    started: impl FnOnce(),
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
    let (mut seen, mut changed) = (0, Instant::now());
    let group = rustix::process::Pid::from_raw(child.id() as i32);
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
        let size = fs::metadata(log).map_or(0, |meta| meta.len());
        if size != seen {
            (seen, changed) = (size, Instant::now());
        }
        let ended = if began.elapsed() >= limits.wall {
            Some(Ended::Wall)
        } else if changed.elapsed() >= limits.stall {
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
    let actor = board["actor"].as_str().unwrap_or_default();
    super::cron_work::stopped(board)
        .into_iter()
        .filter(|(task, sortie)| recovery.quiet(task, sortie))
        .map(|(task, sortie)| {
            let handoff = super::super::report_commit::handoff_branch(actor, &task);
            (task, sortie, handoff)
        })
        .collect()
}

fn handed_path(state: &Path) -> std::path::PathBuf {
    state.join("cron-handed")
}

/// One stopped task per turn, after the last one handed out so none is starved.
fn next_stopped<'a>(
    stopped: &'a [(String, String, String)],
    last: &str,
) -> Option<&'a (String, String, String)> {
    let after = stopped.iter().position(|(task, _, _)| task == last);
    let index = after.map_or(0, |index| index + 1);
    stopped.get(index).or_else(|| stopped.first())
}

pub(super) struct Turn<'a> {
    pub ac: &'a Path,
    pub endpoint: &'a str,
    pub key: &'a Path,
    pub scratch: &'a str,
    pub stopped: Option<&'a (String, String, String)>,
    pub tasks: &'a [String],
}

pub(super) fn prompt(turn: &Turn) -> String {
    let Turn {
        ac,
        endpoint,
        key,
        scratch,
        stopped,
        tasks,
    } = turn;
    let (opening, resume) = match stopped {
        Some((task, sortie, branch)) => (
            LINE.to_owned(),
            format!(
                "First continue the stopped task {task} with its existing sortie {sortie} from the saved commits of its handoff branch {branch}; if Git refuses the branch because another work copy holds it, work on a detached HEAD at its tip and push HEAD:refs/heads/{branch}. Read its full task conversation and acknowledge each incoming current digest before reporting with that sortie; do not take it again."
            ),
        ),
        None => (
            LINE.replace(" (or continue one that stopped)", ""),
            "Take only a ready task.".to_owned(),
        ),
    };
    format!(
        "{opening}\nAC is `{}`, ENDPOINT is `{endpoint}` and KEY is {}. Write all workspace request files and other temporary files in `{scratch}`, not in the checkout. {resume} Leave every other running or waiting task alone: a live member may hold it. Other members run under your session name at the same time, so commit on and push only your task's handoff branch, which your take receipt names as handoff. Ready now (first {} of {}): {}.",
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
    let board = client::json_call(endpoint, key, "state", None)?;
    let recovery = super::cron_recovery::recover()?;
    let early = super::cron_work::give_back(endpoint, key, &board);
    let early = match early {
        Ok((_, refused)) => refused,
        Err(error) => vec![error.to_string()],
    };
    let mut tasks = ready(&board);
    let stopped = continuable(&recovery, &board);
    let mut opened = Value::Null;
    if stopped.is_empty() && tasks.len() <= recovery.pending {
        let after;
        (opened, after) = super::cron_work::open_uncovered(endpoint, key, &board);
        tasks = after.as_ref().map_or(tasks, ready);
    }
    if stopped.is_empty() && tasks.len() <= recovery.pending {
        return Ok(json!({
            "act": if tasks.is_empty() { "idle" } else { "covered" }, "ready": tasks.len(),
            "live": recovery.live, "unknown": recovery.unknown, "pending": recovery.pending, "recovered": recovery.released, "held": recovery.held,
            "route_return": early, "opened": opened,
        }));
    }
    let cursor = read_cursor(state);
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)?
        .as_secs();
    let usable = |cli: &str| on_path(cli) && !super::cron_limit::limited(state, cli, now);
    let Some((index, cli)) = choose(clis, cursor, &usable) else {
        return Ok(
            json!({"act": "no_cli", "ready": tasks.len(), "wanted": clis, "live": recovery.live, "unknown": recovery.unknown, "held": recovery.held, "route_return": early, "opened": opened}),
        );
    };
    let ac = std::env::current_exe()?;
    let key = fs::canonicalize(key)?;
    let owner = match super::cron_recovery::owner(cli) {
        Ok(owner) => owner,
        Err(error) => {
            return Ok(json!({
                "act": "unobservable", "ready": tasks.len(), "recovered": recovery.released,
                "live": recovery.live, "unknown": recovery.unknown, "held": recovery.held, "reason": error.to_string(), "route_return": early, "opened": opened,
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
                "live": recovery.live, "unknown": recovery.unknown, "held": recovery.held, "reason": error.to_string(), "opened": opened,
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
    let handed = next_stopped(
        &stopped,
        &fs::read_to_string(handed_path(state)).unwrap_or_default(),
    );
    super::cron_recovery::starting(
        Path::new(&tree),
        &token,
        &owner,
        handed.map(|(task, _, _)| task.as_str()),
        &super::cron_work::sorties(&board),
    )?;
    if let Some((task, _, _)) = handed {
        let _ = fs::write(handed_path(state), task);
    }
    let _ = fs::write(cursor_path(state), ((index + 1) % clis.len()).to_string());
    let prompt = prompt(&Turn {
        ac: &ac,
        endpoint,
        key: &key,
        scratch: &scratch,
        stopped: handed,
        tasks: &tasks,
    });
    let argv = argv(cli, &prompt).ok_or("unsupported CLI")?;
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)?
        .as_nanos();
    let log = state.join(format!("turn-{token}-{nonce}.log"));
    let mut command = Command::new(&ac);
    command
        .args(["worker", "cron-supervise"])
        .arg(super::cron_recovery::group_file(Path::new(&tree))?)
        .args(&argv)
        .env(
            super::cron_recovery::TASKS_ENV,
            super::cron_recovery::tasks_file(Path::new(&tree))?,
        )
        .current_dir(&tree);
    let group = super::cron_recovery::group_file(Path::new(&tree))?;
    let ended = run_bounded(command, &log, limits, || {
        let waited = Instant::now();
        while !group.exists() && waited.elapsed() < Duration::from_secs(10) {
            std::thread::sleep(Duration::from_millis(20));
        }
        guard.take();
    });
    guard.take();
    let limit = match &ended {
        Ok(Ended::Exit(Some(0))) => None,
        _ => super::cron_limit::record(state, cli, &log),
    };
    let disposition =
        super::cron_recovery::lock().and_then(|_guard| super::cron_recovery::settle(&token));
    let returned = client::json_call(endpoint, &key, "state", None)
        .and_then(|board| super::cron_work::give_back(endpoint, &key, &board));
    Ok(json!({
        "act": "ran", "cli": cli, "limited_until": limit, "ready": tasks.len(), "log": log, "opened": opened,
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
        assert_eq!(
            continuable(&recovery(Vec::new()), &board),
            [(
                "r".to_owned(),
                "s".to_owned(),
                super::super::super::report_commit::handoff_branch("cron", "r")
            )]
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
        let tasks = ["ready-one".to_owned()];
        let stopped = ["a", "b"].map(|id| (id.to_owned(), format!("s-{id}"), format!("h-{id}")));
        let turn = |stopped| {
            prompt(&Turn {
                ac: Path::new("/bin/ac"),
                endpoint: "http://endpoint",
                key: Path::new("/key"),
                scratch: "/scratch",
                stopped,
                tasks: &tasks,
            })
        };
        let handed = turn(stopped.first());
        assert!(handed.contains("continue the stopped task a with its existing sortie s-a"));
        assert!(!handed.contains("s-b"));
        let none = turn(None);
        assert!(none.contains("Take only a ready task."));
        assert!(!none.contains("continue one that stopped"));
        for said in [handed, none] {
            assert!(said.contains("Leave every other running or waiting task alone"));
            assert!(said.contains("ready-one"));
        }
        let next = |last| next_stopped(&stopped, last).map(|(id, _, _)| id.as_str());
        assert_eq!(next(""), Some("a"));
        assert_eq!(next("a"), Some("b"));
        assert_eq!(next("b"), Some("a"));
        assert_eq!(next_stopped(&[], "a"), None);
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
}
