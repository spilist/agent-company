use super::cron_recovery::Disposition;
use super::cron_work::{Stopped, listed};
use super::*;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const LINE: &str = "Use the member skill (.agents/skills/member/SKILL.md in this checkout) to advance the team along its goals: no task is assigned, so read the board, take one ready task (or continue one that stopped), carry it to a report or a wait, then end your turn. If a take is refused because another member took it first, take another.";

pub(super) struct Limits {
    pub wall: Duration,
    pub stall: Duration,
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
        let ended = if let Some(status) = child.try_wait()? {
            Some(Ended::Exit(status.code()))
        } else if began.elapsed() >= limits.wall {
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
) -> Vec<Stopped> {
    super::cron_work::stopped(board)
        .into_iter()
        .filter(|stopped| recovery.quiet(stopped))
        .collect()
}

fn handed_path(state: &Path) -> std::path::PathBuf {
    state.join("cron-handed")
}

fn next_stopped<'a>(stopped: &'a [Stopped], last: &str) -> Option<&'a Stopped> {
    let after = stopped.iter().position(|s| s.task == last);
    let index = after.map_or(0, |index| index + 1);
    stopped.get(index).or_else(|| stopped.first())
}

pub(super) fn judge_prompt(turn: &Turn, task: &str, report: &str) -> String {
    let Turn {
        ac,
        endpoint,
        key,
        scratch,
        ..
    } = turn;
    format!(
        "You are the judge of one delivered report: report {report} of task {task}. Do not take any task and change no file in the checkout.\nAC is `{}`, ENDPOINT is `{endpoint}` and KEY is {}. Write all workspace request files and other temporary files in `{scratch}`. Read the task with `AC workspace task ENDPOINT KEY {task}`: its requirements with the original words they quote, the report and its evidence, and the full task conversation. Check the delivered result itself against them; the report's own claims are not proof. The checkout is the repository's HEAD: when the report names a commit, inspect that commit. Then record one `assess` of that report, accept or reject, with the request `AC workspace describe assess` shows; a reject says what a member must fix. If you cannot decide, record no verdict, say why in one comment on the task conversation and end your turn.",
        ac.display(),
        key.display(),
    )
}

pub(super) struct Turn<'a> {
    pub ac: &'a Path,
    pub endpoint: &'a str,
    pub key: &'a Path,
    pub scratch: &'a str,
    pub stopped: Option<&'a Stopped>,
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
        tasks,
        not_now,
    } = turn;
    let (opening, resume) = match stopped {
        Some(Stopped {
            task,
            sortie,
            handoff: branch,
            ..
        }) => (
            LINE.to_owned(),
            format!(
                "First continue the stopped task {task} with its existing sortie {sortie} from the saved commits of its handoff branch {branch}; if Git refuses the branch because another work copy holds it, work on a detached HEAD at its tip and push HEAD:refs/heads/{branch}. Read its full task conversation and acknowledge each incoming current digest before reporting or waiting with that sortie; do not take it again."
            ),
        ),
        None => (
            LINE.replace(" (or continue one that stopped)", ""),
            "Take only a ready task. Read its full task conversation and acknowledge each incoming current digest before reporting or waiting.".to_owned(),
        ),
    };
    format!(
        "{opening}\nAC is `{}`, ENDPOINT is `{endpoint}` and KEY is {}. Write all workspace request files and other temporary files in `{scratch}`, not in the checkout. {resume} Leave every other running or waiting task alone: a live member may hold it. Other members run under your session name at the same time, so commit on and push only your task's handoff branch, which your take receipt names as handoff. Takeable now, best first by the shared selection (first {} of {}): {}. A listed released wait is ready too: take it and continue from the commit its wait names. Not takeable now, so do not take: {}. If a take is refused, read `{} workspace select {endpoint} {}` again and take its first candidate.",
        ac.display(),
        key.display(),
        tasks.len().min(8),
        tasks.len(),
        listed(tasks),
        listed(not_now),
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
    let read = crate::workspace::next_work::select_call(endpoint, key);
    let recovery = super::cron_recovery::recover()?;
    let (board, reread, early) = match read
        .and_then(|board| super::cron_work::settle_routes(endpoint, key, board))
    {
        Ok(read) => read,
        Err(error) => {
            return Ok(json!({
                "act": "unreadable", "reason": error.to_string(), "live": recovery.live,
                "unknown": recovery.unknown, "recovered": recovery.released, "held": recovery.held
            }));
        }
    };
    let current = reread.as_ref().unwrap_or(&board);
    let (mut tasks, mut not_now) = super::cron_work::ready(current);
    let mut rest = current["rest"].clone();
    let stopped = super::cron_work::unoffered(state, continuable(&recovery, &board));
    let actor = board["actor"].as_str().unwrap_or_default().to_owned();
    let busy = |task: &str| recovery.holds(task);
    let judged = |task: &str| recovery.names(task);
    let reports = super::cron_work::reports(state, current, &busy, &judged);
    let mut unshown =
        super::cron_work::show_unjudged(state, endpoint, key, &actor, &reports.unjudged).err();
    let owned = (stopped.len() + reports.fresh.len()) as u64;
    let pending = recovery.pending as u64;
    let admit = |ready: &[String]| generated::cron_admit(owned, ready.len() as u64, pending);
    let mut opened = Value::Null;
    if !admit(&tasks) && !super::cron_work::withheld(current) {
        let after;
        (opened, after) = super::cron_work::open_uncovered(endpoint, key, current);
        if let Some(after) = after {
            (tasks, not_now) = super::cron_work::ready(&after);
            rest = after["rest"].clone();
        }
    }
    if !admit(&tasks) {
        return Ok(json!({
            "act": if tasks.is_empty() { "idle" } else { "covered" }, "ready": tasks.len(),
            "not_now": not_now, "rest": rest,
            "live": recovery.live, "unknown": recovery.unknown, "pending": recovery.pending, "recovered": recovery.released, "held": recovery.held,
            "route_return": early, "opened": opened,
            "unjudged": named(&reports.unjudged), "unshown": unshown.map(|e| e.to_string()),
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
    // Stopped own work first, then a report to judge, then new work.
    let judging = reports.fresh.first().filter(|_| handed.is_none());
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)?
        .as_nanos();
    let log = state.join(format!("turn-{token}-{nonce}.log"));
    super::cron_recovery::starting(
        Path::new(&tree),
        &token,
        &owner,
        handed
            .map(|stopped| stopped.task.as_str())
            .or(judging.map(|report| report.task.as_str())),
        &super::cron_work::sorties(&board),
        &log,
    )?;
    if judging.is_some() {
        super::cron_recovery::judging(Path::new(&tree))?;
    }
    if let Some(judging) = judging {
        super::cron_work::launching_report(state, judging)?;
    }
    let binding = super::progress::cron_file(Path::new(&tree), super::progress::CRON_MEMBER)
        .ok_or("Slot tree has no parent")?;
    if let Some(Stopped { task, sortie, .. }) = handed {
        super::progress::write_binding(&binding, task, sortie)?;
        let _ = fs::write(handed_path(state), task);
    }
    let _ = fs::write(cursor_path(state), ((index + 1) % clis.len()).to_string());
    let turn = Turn {
        ac: &ac,
        endpoint,
        key: &key,
        scratch: &scratch,
        stopped: handed,
        tasks: &tasks,
        not_now: &not_now,
    };
    let prompt = match judging {
        Some(judging) => judge_prompt(&turn, &judging.task, &judging.report),
        None => prompt(&turn),
    };
    let argv = argv(cli, &prompt).ok_or("unsupported CLI")?;
    let mut command = Command::new(&ac);
    command
        .args(["worker", "cron-supervise"])
        .arg(super::cron_recovery::group_file(Path::new(&tree))?)
        .args(&argv)
        .env("AC_CRON_MEMBER", &binding)
        .env(
            super::cron_recovery::TASKS_ENV,
            super::cron_recovery::tasks_file(Path::new(&tree))?,
        )
        .current_dir(&tree);
    let record = super::progress::cron_file(Path::new(&tree), super::progress::CRON_RECORD)
        .ok_or("Slot tree has no parent")?;
    let bound = u64::try_from(limits.stall.as_millis()).unwrap_or(u64::MAX);
    let group = super::cron_recovery::group_file(Path::new(&tree))?;
    let ended = run_bounded(
        command,
        &log,
        limits,
        || {
            let waited = Instant::now();
            while generated::cron_hold(group.exists(), waited.elapsed() >= Duration::from_secs(10))
            {
                std::thread::sleep(Duration::from_millis(20));
            }
            guard.take();
        },
        stall_check(
            token.clone(),
            PathBuf::from(&tree),
            record,
            log.clone(),
            bound,
        ),
    );
    guard.take();
    let mut offered = super::cron_work::offered(state, handed, &ended);
    if let Some(judging) = judging {
        offered = offered.and(super::cron_work::handed_report(state, judging, &ended));
    }
    let limit = match &ended {
        Ok(Ended::Exit(Some(0))) => None,
        _ => super::cron_limit::record(state, cli, &log),
    };
    let disposition =
        super::cron_recovery::lock().and_then(|_guard| super::cron_recovery::settle(&token));
    let after = crate::workspace::next_work::select_call(endpoint, &key);
    let mut unjudged = Vec::new();
    if let Ok(after) = &after {
        let left = super::cron_work::reports(state, after, &|_| false, &|_| false).unjudged;
        unshown = super::cron_work::show_unjudged(state, endpoint, &key, &actor, &left).err();
        unjudged = named(&left)
            .into_iter()
            .map(str::to_owned)
            .collect::<Vec<_>>();
    }
    let returned = after.and_then(|board| super::cron_work::give_back(endpoint, &key, &board));
    Ok(json!({
        "act": "ran", "cli": cli, "judged": judging.map(|j| &j.report), "unjudged": unjudged, "unshown": unshown.map(|e| e.to_string()), "limited_until": limit, "ready": tasks.len(), "log": log, "opened": opened,
        "live": recovery.live, "unknown": recovery.unknown, "held": recovery.held,
        "routes_returned": returned.as_ref().ok().map(|(count, _)| count),
        "route_return": returned.as_ref().map_or_else(|error| vec![error.to_string()], |(_, refused)| early.iter().chain(refused).cloned().collect()),
        "offer_unsaved": offered.err().map(|error| error.to_string()),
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

fn named(reports: &[super::cron_work::Judging]) -> Vec<&str> {
    reports.iter().map(|j| j.report.as_str()).collect()
}

fn stall_check(
    token: String,
    tree: PathBuf,
    record: PathBuf,
    log: PathBuf,
    bound: u64,
) -> impl FnMut(i32, u64) -> bool {
    let mut checked = 0;
    move |launcher, now| {
        if now < checked + 1000 {
            return false;
        }
        checked = now;
        let claim = super::progress::Claim {
            token: &token,
            tree: &tree,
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
    }
}

#[cfg(test)]
#[path = "cron_tests.rs"]
mod tests;
