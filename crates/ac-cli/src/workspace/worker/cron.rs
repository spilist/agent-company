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

const HEARTBEAT: Duration = Duration::from_secs(300);

fn heartbeat(
    over: &std::sync::atomic::AtomicBool,
    every: Duration,
    mut ping: impl FnMut() -> Result<Value>,
) {
    let mut next = Instant::now();
    while !over.load(std::sync::atomic::Ordering::Relaxed) {
        let now = Instant::now();
        if now >= next {
            let _ = ping();
            next += every;
            let after = Instant::now();
            if next <= after {
                next = after + every;
            }
        }
        let wait = next
            .saturating_duration_since(Instant::now())
            .min(Duration::from_millis(200));
        std::thread::sleep(wait);
    }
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
    let turn_over = std::sync::atomic::AtomicBool::new(false);
    let ended = std::thread::scope(|scope| {
        scope.spawn(|| {
            heartbeat(&turn_over, HEARTBEAT, || {
                client::json_call(endpoint, &key, "heard", None)
            })
        });
        let ended = run_bounded(command, &log, limits, || {
            let waited = Instant::now();
            while !group.exists() && waited.elapsed() < Duration::from_secs(10) {
                std::thread::sleep(Duration::from_millis(20));
            }
            guard.take();
        });
        turn_over.store(true, std::sync::atomic::Ordering::Relaxed);
        ended
    });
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
}
