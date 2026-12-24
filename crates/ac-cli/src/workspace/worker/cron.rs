use super::admission::Stop;
use super::cron_recovery::Disposition;
use super::cron_work::{Stopped, listed};
use super::*;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const LINE: &str = "Use the member skill (.agents/skills/member/SKILL.md in this checkout) to advance the team along its goals: no task is assigned, so take one ready task listed below (or continue one that stopped), reading it with `ac workspace task` and never the whole workspace with `show`, carry it to a report or a wait, then end your turn. If a take is refused because another member took it first, take another.";

pub(super) struct Limits {
    pub wall: Duration,
    pub stall: Duration,
}

pub(super) fn argv(admitted: &super::admission::Admitted, prompt: &str) -> Option<Vec<String>> {
    let mut argv: Vec<String> = ac_agents::worker::turn(admitted.cli())?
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
        .find(|&index| ac_agents::worker::turn(clis[index]).is_some() && present(clis[index]))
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
            continues,
            ..
        }) => (
            LINE.to_owned(),
            format!(
                "First continue the stopped task {task} with its existing sortie {sortie} {}; if Git refuses the branch because another work copy holds it, work on a detached HEAD at its tip and push HEAD:refs/heads/{branch}. Read its full task conversation and acknowledge each incoming current digest before reporting or waiting with that sortie; do not take it again.",
                continues.as_ref().map_or_else(
                    || format!("from the saved commits of its handoff branch {branch}"),
                    |saved| format!(
                        "from its saved commit {saved}: git fetch, then use the tip of its handoff branch {branch} only if `git merge-base --is-ancestor {saved} origin/{branch}` succeeds, else check out {saved}; if origin lacks it, wait and say so"
                    )
                )
            ),
        ),
        None => (
            LINE.replace(" (or continue one that stopped)", ""),
            "Take only a ready task. Read its full task conversation and acknowledge each incoming current digest before reporting or waiting.".to_owned(),
        ),
    };
    format!(
        "{opening}\nAC is `{}`, ENDPOINT is `{endpoint}` and KEY is {}. Write all workspace request files and other temporary files in `{scratch}`, not in the checkout. {resume} Leave every other running or waiting task alone: a live member may hold it. Other members run under your session name at the same time, so commit on and push only your task's handoff branch, which your take receipt names as handoff. Takeable now, best first by the shared selection (first {} of {}): {}. A listed released wait is ready too. Take a task with `ac workspace apply` from this checkout. When its receipt has `continues`, do what that says first. Not takeable now, so do not take: {}. If a take is refused, read `{} workspace select {endpoint} {}` again and take its first candidate.",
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
    let read = crate::workspace::next_work::cron_call(endpoint, key);
    let recovery = super::cron_recovery::recover()?;
    let (board, reread, mut early, later) = match read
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
    let parse_starts = |board: Result<&Value>| {
        board.and_then(|board| {
            serde_json::from_value(board["starts"].clone())
                .map_err(|error| format!("start settings: {error}; update the server").into())
        })
    };
    let judged = |board: Result<&Value>| super::admission::wake(parse_starts(board));
    let admission = judged(Ok(current));
    let (mut tasks, mut not_now) = super::cron_work::ready(&recovery.free(current));
    let mut rest = current["rest"].clone();
    let (mut stopped, spent) = super::cron_work::unoffered(state, continuable(&recovery, &board));
    let spent: Vec<_> = (spent.iter())
        .map(|s| format!("{}: {}", s.task, s.unread.join(", ")))
        .collect();
    let (owned, pending) = (stopped.len() as u64, recovery.pending as u64);
    let admit = |ready: &[String]| generated::cron_admit(owned, ready.len() as u64, pending);
    let mut opened = Value::Null;
    if admission.stop.is_none() && !admit(&tasks) && !super::cron_work::withheld(current) {
        let after;
        (opened, after) = super::cron_work::open_uncovered(endpoint, key, current);
        if let Some(after) = after {
            (tasks, not_now) = super::cron_work::ready(&recovery.free(&after));
            rest = after["rest"].clone();
        }
    }
    if admission.stop.is_some() || !admit(&tasks) {
        early.extend(super::cron_work::give_back_or_say(endpoint, key, &board, &later).1);
        guard.take();
        return Ok(json!({
            "act": match &admission.stop {
                Some(stop) => stop.act(),
                None if tasks.is_empty() => "idle",
                None => "covered",
            },
            "reason": admission.stop.as_ref().map(Stop::says),
            "ready": tasks.len(),
            "not_now": not_now, "rest": rest, "offers_spent": spent,
            "live": recovery.live, "unknown": recovery.unknown, "pending": recovery.pending, "recovered": recovery.released, "held": recovery.held,
            "route_return": early, "opened": opened,
        }));
    }
    let (base_url, cursor, now) = (super::base().ok(), read_cursor(state), now_ms() / 1000);
    let snap = super::admission::quotas(base_url.as_deref());
    let gate = |board: Result<&Value>, cli: &str, snap: &Value| {
        let settings = parse_starts(board).map_err(|e| e.to_string());
        let facts = super::admission::Facts {
            settings: settings.as_ref().map_err(String::as_str),
            base: base_url.as_deref(),
            quotas: snap,
            store: Some(state),
            automatic: true,
        };
        facts.admit(cli, None, false)
    };
    let gate_reasons = std::cell::RefCell::new(Vec::<String>::new());
    let usable = |cli: &str| {
        let allowed = match gate(Ok(current), cli, &snap) {
            Ok(_) => true,
            Err(refusal) => {
                gate_reasons.borrow_mut().push(refusal.reason);
                false
            }
        };
        allowed && on_path(cli) && !super::cron_limit::limited(state, cli, now)
    };
    let refused = |admission: &super::admission::Admission,
                   none: &'static str,
                   extra: Option<String>| {
        json!({
            "act": admission.stop.as_ref().map_or(none, Stop::act),
            "reason": extra.or_else(|| admission.stop.as_ref().map(Stop::says)), "skipped": admission.skipped,
            "ready": tasks.len(), "wanted": clis, "live": recovery.live, "unknown": recovery.unknown, "held": recovery.held,
            "route_return": early, "opened": opened,
        })
    };
    let Some((index, cli)) = choose(clis, cursor, &usable) else {
        let reasons = gate_reasons.into_inner();
        return Ok(refused(
            &admission,
            "no_cli",
            (!reasons.is_empty()).then(|| reasons.join("; ")),
        ));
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
    let field = |name: &str| {
        let value = claim[name].as_str().map(str::to_owned);
        value.ok_or_else(|| format!("claim has no {name}"))
    };
    let token = field("token")?;
    let now = crate::workspace::next_work::cron_call(endpoint, &key);
    let now_ref = now.as_ref().map_err(|error| error.to_string().into());
    let admission = judged(now_ref);
    let live = now
        .as_ref()
        .map(super::cron_work::stopped)
        .unwrap_or_default();
    stopped.retain(|s| live.iter().any(|now| now.sortie == s.sortie));
    let work = !stopped.is_empty() || !tasks.is_empty();
    let admitted = (work && admission.stop != Some(Stop::Overloaded)).then(|| {
        let fresh = super::admission::quotas(base_url.as_deref());
        gate(now.as_ref().map_err(|e| e.to_string().into()), cli, &fresh)
    });
    let admitted = match admitted {
        Some(Ok(token)) => token,
        Some(Err(refusal)) => {
            slots::release(&token, false)?;
            return Ok(refused(&admission, "no_cli", Some(refusal.reason)));
        }
        None => {
            slots::release(&token, false)?;
            return Ok(refused(
                &admission,
                if work { "no_cli" } else { "idle" },
                None,
            ));
        }
    };
    let (tree, scratch) = (field("tree")?, field("scratch")?);
    let handed = next_stopped(
        &stopped,
        &fs::read_to_string(handed_path(state)).unwrap_or_default(),
    );
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)?
        .as_nanos();
    let log = state.join(format!("turn-{token}-{nonce}.log"));
    super::cron_recovery::starting(
        Path::new(&tree),
        &token,
        &owner,
        handed.map(|stopped| stopped.task.as_str()),
        &super::cron_work::sorties(&board),
        &log,
    )?;
    let binding = super::progress::cron_file(Path::new(&tree), super::progress::CRON_MEMBER)
        .ok_or("Slot tree has no parent")?;
    if let Some(Stopped { task, sortie, .. }) = handed {
        super::progress::write_binding(&binding, task, sortie)?;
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
        not_now: &not_now,
    });
    let argv = argv(&admitted, &prompt).ok_or("unsupported CLI")?;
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
    let counted = super::cron_work::offer(state, handed, |count| count + 1);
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
    let limit = match &ended {
        Ok(Ended::Exit(Some(0))) => None,
        _ => super::cron_limit::record(state, cli, &log),
    };
    let guard = super::cron_recovery::lock();
    let disposition = match &guard {
        Ok(_) => super::cron_recovery::settle(&token),
        Err(error) => Err(error.to_string().into()),
    };
    let after = crate::workspace::next_work::cron_call(endpoint, &key);
    let offered = super::cron_work::offered(state, handed, &ended, after.as_ref().ok());
    let returned = after.and_then(|board| {
        let routes = super::cron_work::returnable(&board);
        super::cron_work::give_back(endpoint, &key, &board, &routes)
    });
    Ok(json!({
        "act": "ran", "cli": cli, "limited_until": limit, "ready": tasks.len(), "log": log, "opened": opened,
        "live": recovery.live, "unknown": recovery.unknown, "held": recovery.held,
        "routes_returned": returned.as_ref().ok().map(|(count, _)| count),
        "route_return": returned.as_ref().map_or_else(|error| vec![error.to_string()], |(_, refused)| early.iter().chain(refused).cloned().collect()),
        "offers_spent": spent, "offer_unsaved": counted.and(offered).err().map(|error| error.to_string()),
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
