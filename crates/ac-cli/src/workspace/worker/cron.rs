use super::cron_recovery::Disposition;
use super::*;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const LINE: &str = "Use the member skill (.agents/skills/member/SKILL.md in this checkout) to advance the team along its goals: no task is assigned, so read the board, take one ready task (or continue one that stopped), carry it to a report or a wait, then end your turn. If a take is refused because another member took it first, take another.";

pub(super) struct Limits {
    pub wall: Duration,
    pub stall: Duration,
}

/// The takeable work in the shared selection order (`selection::rows`), each with its ground and
/// repository, and the ready work a member must not take now with the reason.
pub(super) fn ready(board: &Value) -> (Vec<String>, Vec<String>) {
    let rows = board["selection"].as_array().map_or(&[][..], Vec::as_slice);
    let text = |row: &Value, key: &str| row[key].as_str().unwrap_or("").to_owned();
    let takeable = rows
        .iter()
        .filter(|row| row["candidate"] == true)
        .map(|row| {
            format!(
                "{} ({}, {})",
                text(row, "task"),
                text(row, "ground"),
                text(row, "repository")
            )
        })
        .collect();
    let not_now = rows
        .iter()
        .filter(|row| row["candidate"] != true && row["phase"] == "ready")
        .map(|row| {
            let codes: Vec<String> = row["blocked"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|b| text(b, "code"))
                .collect();
            format!("{} ({})", text(row, "task"), codes.join(", "))
        })
        .collect();
    (takeable, not_now)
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
    pub not_now: &'a [String],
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
        not_now,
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
        "{opening}\nAC is `{}`, ENDPOINT is `{endpoint}` and KEY is {}. Write all workspace request files and other temporary files in `{scratch}`, not in the checkout. Continue your existing task, sortie and handoff branch first if listed: {stopped:?}.{unsettled} Read its full task conversation and acknowledge each incoming current digest before reporting with that existing sortie; do not take it again. Other members run under your session name at the same time, so commit on and push only your task's handoff branch, which your take receipt names as handoff. Takeable now, best first by the shared selection (first {} of {}): {}. Not takeable now, so do not take: {}. If a take is refused, read `{} workspace select {endpoint} {}` again and take its first candidate.",
        ac.display(),
        key.display(),
        tasks.len().min(8),
        tasks.len(),
        tasks.iter().take(8).cloned().collect::<Vec<_>>().join(", "),
        if not_now.is_empty() {
            "none".to_owned()
        } else {
            not_now
                .iter()
                .take(8)
                .cloned()
                .collect::<Vec<_>>()
                .join(", ")
        },
        ac.display(),
        key.display(),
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
    // One narrow read names takeable work and this session's own routes and sorties; when it
    // cannot be read the wake starts and continues nothing rather than guess from phase alone.
    let unreadable = |error: Box<dyn std::error::Error>| {
        json!({"act": "unreadable", "reason": error.to_string(), "live": recovery.live,
            "unknown": recovery.unknown, "recovered": recovery.released, "held": recovery.held})
    };
    let mut board = match client::select_call(endpoint, key) {
        Ok(board) => board,
        Err(error) => return Ok(unreadable(error)),
    };
    let early = match super::cron_work::give_back(endpoint, key, &board) {
        Ok((returned, refused)) => {
            if returned > 0 {
                board = match client::select_call(endpoint, key) {
                    Ok(board) => board,
                    Err(error) => return Ok(unreadable(error)),
                };
            }
            refused
        }
        Err(error) => vec![error.to_string()],
    };
    let (tasks, not_now) = ready(&board);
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
    super::cron_recovery::starting(Path::new(&tree), &token, &owner)?;
    let _ = fs::write(cursor_path(state), ((index + 1) % clis.len()).to_string());
    let prompt = prompt(&Turn {
        ac: &ac,
        endpoint,
        key: &key,
        scratch: &scratch,
        stopped: &stopped,
        quiet: recovery.quiet(),
        tasks: &tasks,
        not_now: &not_now,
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
    let disposition =
        super::cron_recovery::lock().and_then(|_guard| super::cron_recovery::settle(&token));
    let returned = client::select_call(endpoint, &key)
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
        let tasks = ["ready-one (goal, ac)".to_owned()];
        let not_now = ["ws-state-build-1 (automatic_incident)".to_owned()];
        let turn = |quiet| {
            prompt(&Turn {
                ac: Path::new("/bin/ac"),
                endpoint: "http://endpoint",
                key: Path::new("/key"),
                scratch: "/scratch",
                stopped: &[],
                quiet,
                tasks: &tasks,
                not_now: &not_now,
            })
        };
        let unsettled = "continue none this turn and take only a ready task";
        assert!(turn(false).contains(unsettled));
        assert!(!turn(true).contains(unsettled));
        assert!(turn(false).contains("ready-one (goal, ac)"));
        assert!(turn(true).contains("do not take: ws-state-build-1 (automatic_incident)"));
        assert!(turn(true).contains("/bin/ac workspace select http://endpoint /key"));
        assert!(!turn(false).contains("continue one that stopped"));
        assert!(turn(true).contains("continue one that stopped"));
    }

    #[test]
    fn only_selection_candidates_wake_a_member_and_blocked_ready_work_is_named() {
        let board = json!({"selection": [
            {"task": "b", "candidate": true, "phase": "ready", "ground": "recovery", "repository": "ac"},
            {"task": "d", "candidate": true, "phase": "ready", "ground": "goal", "repository": "ac"},
            {"task": "ws-state-build-1", "candidate": false, "phase": "ready",
                "blocked": [{"code": "automatic_incident"}]},
            {"task": "c", "candidate": false, "phase": "running", "blocked": [{"code": "phase"}]},
        ]});
        let (takeable, not_now) = ready(&board);
        assert_eq!(takeable, ["b (recovery, ac)", "d (goal, ac)"]);
        assert_eq!(not_now, ["ws-state-build-1 (automatic_incident)"]);
        // A ready task without a selection row (an older server, or phase alone) wakes nobody.
        let phase_only = json!({"journal": {"tasks": [{"id": "x", "state": {"phase": "ready"}}]}});
        assert!(ready(&phase_only).0.is_empty());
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
