use super::admission::Stop;
use super::cron_recovery::Disposition;
use super::cron_work::{OFFERS, Stopped, prompt};
use super::this_machine::now_ms;
use super::{Result, accounts, generated, slots, this_machine, wake_files};
use serde_json::{Value, json};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};
use std::{fs, path::Path};

pub(super) struct Limits {
    pub wall: Duration,
    pub stall: Duration,
}

pub(super) fn argv(admitted: &super::admission::Admitted, prompt: &str) -> Option<Vec<String>> {
    let spec = ac_agents::worker::turn(admitted.cli())?;
    let mut argv = vec![spec.argv[0].to_owned()];
    if let Some(flag) = spec.prompt_flag {
        argv.extend([flag.to_owned(), prompt.to_owned()]);
    }
    argv.extend(spec.argv[1..].iter().map(|word| (*word).to_owned()));
    if let Some(model) = admitted.model() {
        argv.extend(["--model".to_owned(), model.to_owned()]);
    }
    if spec.prompt_flag.is_none() {
        argv.push(prompt.to_owned());
    }
    Some(argv)
}

fn on_path(program: &str) -> bool {
    use rustix::fs::{Access, access};
    std::env::var_os("PATH").is_some_and(|path| {
        std::env::split_paths(&path).any(|dir| {
            let file = dir.join(program);
            file.is_file() && access(file, Access::EXEC_OK).is_ok()
        })
    })
}

fn choose<'a>(
    clis: &[&'a str],
    cursor: usize,
    mut present: impl FnMut(&str) -> bool,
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

fn saved_new_report(board: &Value, actor: &str, handed: &Stopped) -> bool {
    let valid_id = |v: &Value| v.as_str().is_some_and(|s| !s.trim().is_empty());
    let Some(before) = handed
        .report
        .as_ref()
        .filter(|v| v.is_null() || valid_id(v))
    else {
        return false;
    };
    board["actor"] == actor
        && super::cron_work::rows(&board["journal"]["tasks"]).any(|t| {
            t["id"] == handed.task
                && t["current_sortie"] == handed.sortie
                && t.get("latest_report")
                    .is_some_and(|after| valid_id(after) && after != before)
        })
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
        .filter(|stopped| recovery.quiet(stopped, &board["actor"]))
        .collect()
}

fn at_cursor<T>(items: &[T], cursor: usize, ready: bool) -> Option<&T> {
    items.get(cursor.checked_rem(items.len() + usize::from(ready))?)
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
    let read = crate::next_work::cron_call(endpoint, key);
    let recovery = super::cron_recovery::recover()?;
    let (board, reread, mut early, later) = match read
        .and_then(|board| super::cron_work::settle_routes(endpoint, key, board))
    {
        Ok(read) => read,
        Err(error) => {
            return Ok(json!({
                "act": "unreadable", "reason": error.to_string(), "live": recovery.live,
                "unknown": recovery.unknown, "recovered": recovery.released, "recovered_saved": recovery.saved, "held": recovery.held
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
    let mut spent = Vec::new();
    let mut stopped = continuable(&recovery, current);
    stopped.retain(|s| {
        let next = s.offers(state, None).unwrap_or(false);
        if !next {
            spent.push(format!("{}: {}", s.task, s.unread.join(", ")))
        }
        next
    });
    let (owned, pending) = (stopped.len() as u64, recovery.pending as u64);
    let admit = |ready: usize| generated::cron_admit(owned, ready as u64, pending);
    let mut opened = Value::Null;
    if admission.stop.is_none() && !admit(tasks) && !super::cron_work::withheld(current) {
        let after;
        (opened, after) = super::cron_work::open_uncovered(endpoint, key, current);
        if let Some(after) = after {
            (tasks, not_now) = super::cron_work::ready(&recovery.free(&after));
            rest = after["rest"].clone();
        }
    }
    if admission.stop.is_some() || !admit(tasks) {
        early.extend(super::cron_work::give_back(endpoint, key, &board, &later).1);
        guard.take();
        return Ok(json!({
            "act": match &admission.stop {
                Some(stop) => stop.act(),
                None if tasks == 0
                    && !not_now.iter().any(|row| row.contains("start_held")) =>
                {
                    "idle"
                }
                None => "covered",
            },
            "reason": admission.stop.as_ref().map(Stop::says),
            "ready": tasks,
            "not_now": not_now, "rest": rest, "offers_spent": spent,
            "live": recovery.live, "unknown": recovery.unknown, "pending": recovery.pending, "recovered": recovery.released, "recovered_saved": recovery.saved, "held": recovery.held,
            "route_return": early, "opened": opened,
        }));
    }
    let cursor_path = state.join("cron-cursor");
    let cursor = fs::read_to_string(&cursor_path)
        .ok()
        .and_then(|t| t.trim().parse().ok())
        .unwrap_or(0);
    let base_url = this_machine::base().ok();
    let snap = super::admission::quotas(base_url.as_deref());
    let gate = |board: Result<&Value>, cli: &str, snap: &Value| -> Result<_> {
        let settings = parse_starts(board).map_err(|e| e.to_string());
        ac_agents::worker::worker(cli).ok_or("unsupported CLI")?;
        let account = accounts::discovered_binding(cli)?;
        let secret = account.verified_provider_key(accounts::PROVIDER_KEYS)?;
        let credits = super::admission::uses_credits(cli)
            .then(|| super::machines::credit::collect(secret.as_ref()));
        let facts = super::admission::Facts {
            settings: settings.as_ref().map_err(String::as_str),
            base: base_url.as_deref(),
            quotas: snap,
            credits: credits.as_ref(),
            automatic: true,
        };
        let paused =
            |model: Option<&str>| super::cron_limit::limited(state, cli, model, now_ms() / 1000);
        let admitted = facts.admit_unpaused(cli, Some(&account), paused)?;
        Ok((admitted, account, secret))
    };
    let mut reasons = Vec::new();
    let usable = |cli: &str| match gate(Ok(current), cli, &snap) {
        Ok(_) => on_path(cli),
        Err(refusal) => {
            reasons.push(refusal.to_string());
            false
        }
    };
    let refused = |admission: &super::admission::Admission,
                   none: &'static str,
                   extra: Option<String>| {
        json!({
            "act": admission.stop.as_ref().map_or(none, Stop::act),
            "reason": extra.or_else(|| admission.stop.as_ref().map(Stop::says)), "skipped": admission.skipped,
            "ready": tasks, "wanted": clis, "recovered": recovery.released, "recovered_saved": recovery.saved, "live": recovery.live, "unknown": recovery.unknown, "held": recovery.held,
            "route_return": early, "opened": opened,
        })
    };
    let Some((_, cli)) = choose(clis, cursor, usable) else {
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
        Err(e) => return Ok(refused(&admission, "unobservable", Some(e.to_string()))),
    };
    let claim = match slots::claim(repository, &owner, "HEAD") {
        Ok(claim) => claim,
        Err(error) => {
            let reason = error.to_string();
            if reason.starts_with("No work slot is free")
                || reason.contains("could not be prepared and stays free")
            {
                return Ok(refused(&admission, "no_slot", Some(reason)));
            }
            return Err(error);
        }
    };
    let field = |name: &str| {
        claim[name]
            .as_str()
            .ok_or_else(|| format!("claim has no {name}"))
    };
    let token = field("token")?;
    let now = crate::next_work::cron_call(endpoint, &key);
    let admission = judged(now.as_ref().map_err(|error| error.to_string().into()));
    if admission.stop.is_some() {
        slots::release(token, false)?;
        return Ok(refused(&admission, "no_cli", None));
    }
    let now = now?;
    let mut live = continuable(&recovery, &now);
    live.retain(|s| {
        stopped.iter().any(|prior| prior.sortie == s.sortie)
            && s.offers(state, None).unwrap_or(false)
    });
    let free = recovery.free(&now);
    let candidate = super::cron_work::candidates(&free)
        .next()
        .filter(|_| tasks > 0);
    let continued = at_cursor(&live, cursor, candidate.is_some());
    let tree = Path::new(field("tree")?);
    let actor = now["actor"]
        .as_str()
        .ok_or("Missing wake actor")?
        .to_owned();
    let (handed, now) = match (continued, candidate) {
        (Some(task), _) => (task.clone(), now),
        (None, Some(row)) => match super::cron_work::take(&owner, &actor, endpoint, &key, row) {
            Ok(task) => task,
            Err(error) => {
                let mut result = refused(&admission, "take_failed", Some(error.to_string()));
                result["released"] = slots::release(token, false).is_ok().into();
                return Ok(result);
            }
        },
        _ => {
            slots::release(token, false)?;
            return Ok(refused(&admission, "idle", None));
        }
    };
    let final_check = judged(Ok(&now));
    if final_check.stop.is_some() {
        slots::release(token, false)?;
        return Ok(refused(&final_check, "no_cli", None));
    }
    let fresh = super::admission::quotas(base_url.as_deref());
    let (admitted, account, secret) = match gate(Ok(&now), cli, &fresh) {
        Ok(ready) => ready,
        Err(refusal) => {
            slots::release(token, false)?;
            return Ok(refused(&final_check, "no_cli", Some(refusal.to_string())));
        }
    };
    let nonce = time::OffsetDateTime::now_utc().unix_timestamp_nanos();
    let log = state.join(format!("turn-{token}-{nonce}.log"));
    let prompt = prompt(&ac, endpoint, &key, field("scratch")?, &handed, &not_now);
    let mut os_argv: Vec<std::ffi::OsString> = argv(&admitted, &prompt)
        .ok_or("unsupported CLI")?
        .into_iter()
        .map(Into::into)
        .collect();
    let mut command = Command::new(&ac);
    let credential = super::launch::sign_in(
        &account,
        secret,
        (admitted.model(), super::launch::pi_concurrency),
        &mut os_argv,
        &mut command,
    )?;
    if let Some(row) = super::view::named(&now["selection"], "task", &json!(handed.task)) {
        super::launch::git_identity(&mut command, row);
    }
    super::cron_recovery::starting(
        tree,
        token,
        &owner,
        Some((&handed.task, &handed.sortie, &actor)),
        &super::cron_work::sorties(&now),
        &log,
    )?;
    let _ = fs::write(cursor_path, cursor.saturating_add(1).to_string());
    let group = wake_files::group_file(tree)?;
    command
        .args(["worker", "cron-supervise"])
        .arg(&group)
        .args(&os_argv)
        .env(wake_files::OWNER_ENV, &owner)
        .current_dir(tree);
    let record = wake_files::progress_file(tree)?;
    let bound = u64::try_from(limits.stall.as_millis()).unwrap_or(u64::MAX);
    let counted = handed.offers(state, Some(|n| n + 1));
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
            token.to_owned(),
            tree.to_owned(),
            record,
            log.clone(),
            bound,
        ),
    );
    drop(credential);
    guard.take();
    let limit = match &ended {
        Ok(Ended::Exit(Some(0))) => None,
        _ => super::cron_limit::record(state, cli, admitted.model(), &log),
    };
    let guard = super::cron_recovery::lock();
    let disposition = match &guard {
        Ok(_) => super::cron_recovery::settle(token),
        Err(error) => Err(error.to_string().into()),
    };
    let after = crate::next_work::cron_call(endpoint, &key);
    let answered = after
        .as_ref()
        .is_ok_and(|board| saved_new_report(board, &actor, &handed));
    let offered = match ended {
        _ if answered => handed.offers(state, Some(|_| OFFERS)),
        Ok(Ended::Exit(Some(0)) | Ended::Wall | Ended::Stalled) => counted,
        _ => handed.offers(state, Some(|n| n.saturating_sub(1))),
    };
    let returned = after.map(|board| {
        let routes = super::cron_work::returnable(&board);
        super::cron_work::give_back(endpoint, &key, &board, &routes)
    });
    Ok(json!({
        "act": "ran", "cli": cli, "limited_until": limit, "ready": tasks, "log": log, "opened": opened,
        "live": recovery.live, "unknown": recovery.unknown, "held": recovery.held,
        "offers_spent": spent,"offer_unsaved":offered.err().map(|error|error.to_string()),
        "routes_returned": returned.as_ref().ok().map(|(count, _)| count),
        "route_return": returned.as_ref().map_or_else(|error| vec![error.to_string()], |(_, refused)| early.iter().chain(refused).cloned().collect()),
        "ended": match &ended { Ok(Ended::Exit(code)) => json!({"exit": code}), Ok(other) => json!(format!("{other:?}")), Err(error) => json!(error.to_string()) },
        "released": matches!(&disposition, Ok(Disposition::Released { .. })),
        "saved": match &disposition {
            Ok(Disposition::Released { saved }) => json!(saved),
            _ => Value::Null,
        },
        "recovered_saved": recovery.saved,
        "release": match &disposition {
            Ok(Disposition::Released { .. }) => None,
            Ok(Disposition::Live { .. }) => Some("the turn's slot still has a live process".to_owned()),
            Ok(Disposition::Kept(reason)) => Some(reason.clone()),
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
