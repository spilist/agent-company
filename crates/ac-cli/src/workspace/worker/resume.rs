//! Optional local supervisor for workers waiting on a newer main or commander message.
use super::{
    Result, StartFailure, client, generated, holdings, pass, resume_unreachable, start, sweep,
};
use crate::{journal::prerequisites, slots, storage, workspace::delivery::overlord};
use rusqlite::{OptionalExtension, params};
use serde_json::Value;
use std::{
    fs,
    path::{Path, PathBuf},
    time::Duration,
};

mod asked;
pub(crate) use asked::valid_trigger;
pub(super) use asked::{Asked, asked, waiting_owner};

pub(crate) fn held() -> Result<Vec<(String, Option<String>)>> {
    Ok(holdings::slot_holders(&slots::list()?)?
        .into_iter()
        .map(|slot| (slot.owner, slot.task))
        .collect())
}

/// Local slots and open peer reservations: every starter on the controller must see both.
pub(crate) fn held_all(store: &Path) -> Result<Vec<(String, Option<String>)>> {
    Ok(holdings::locked(store)?.into_held())
}

pub(crate) type HeldSince = (String, Option<String>, Option<i64>);

pub(crate) fn held_saved(store: &Path) -> Result<Vec<HeldSince>> {
    Ok(holdings::saved(store)?.into_held_since())
}

pub(super) const AUTOMATIC: &str = "ar-";

pub(crate) fn prefix(task: &str) -> String {
    format!("{AUTOMATIC}{}-", &storage::digest(task.as_bytes())[..16])
}

pub(crate) fn serialize_launches(store: &Path) -> Result<fs::File> {
    let lock = fs::File::create(store.join("worker-launch.lock"))?;
    lock.lock()?;
    Ok(lock)
}

/// Include a partially recorded automatic start when looking for a collision.
pub(super) fn already_held(held: &[(String, Option<String>)], task: &str, automatic: bool) -> bool {
    holder(held, task, automatic).is_some()
}

/// The first holder `already_held` finds: a session named for the task, or one whose record
/// names it.
pub(crate) fn holder<'a>(
    held: &'a [(String, Option<String>)],
    task: &str,
    automatic: bool,
) -> Option<&'a str> {
    let prefix = prefix(task);
    held.iter()
        .find(|(owner, held_task)| {
            owner.starts_with(&prefix) || (automatic && held_task.as_deref() == Some(task))
        })
        .map(|(owner, _)| owner.as_str())
}

pub(super) fn launch_lock(store: &Path, task: &str, automatic: bool) -> Result<fs::File> {
    launch_lock_except(store, task, automatic, &[])
}

pub(super) fn launch_lock_except(
    store: &Path,
    task: &str,
    automatic: bool,
    ignore: &[String],
) -> Result<fs::File> {
    let lock = serialize_launches(store)?;
    let blocked = held_all(store)?.iter().any(|(owner, held_task)| {
        !ignore.iter().any(|ignored| ignored == owner)
            && (owner.starts_with(&prefix(task))
                || (automatic && held_task.as_deref() == Some(task)))
    });
    if blocked {
        return Err(format!("A worker already holds a slot for task {task}").into());
    }
    Ok(lock)
}

pub(crate) fn repair_key(task: &str, report: &str) -> String {
    format!(
        "repair-{}",
        &storage::digest(format!("{task}:{report}").as_bytes())[..32]
    )
}

pub(super) fn attempts_db(store: &Path) -> Result<rusqlite::Connection> {
    let db = rusqlite::Connection::open(store.join("worker-resume.sqlite"))?;
    db.busy_timeout(Duration::from_secs(5))?;
    db.execute_batch("CREATE TABLE IF NOT EXISTS attempts(task TEXT PRIMARY KEY,report TEXT NOT NULL,trigger TEXT NOT NULL,last TEXT NOT NULL,count INTEGER NOT NULL) STRICT; CREATE TABLE IF NOT EXISTS start_waits(task TEXT PRIMARY KEY,report TEXT NOT NULL,trigger TEXT NOT NULL,deadline INTEGER NOT NULL,cause TEXT NOT NULL) STRICT; DROP TABLE IF EXISTS retry_after;")?;
    Ok(db)
}

pub(super) fn next_attempt(
    db: &rusqlite::Connection,
    task: &str,
    report: &str,
    trigger: &str,
) -> Result<Option<(u64, u64)>> {
    let previous: Option<(String, String, String, i64)> = db
        .query_row(
            "SELECT report,trigger,last,count FROM attempts WHERE task=?1",
            [task],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .optional()?;
    let same = previous
        .as_ref()
        .is_some_and(|(r, t, _, _)| r == report && t == trigger);
    let count = u64::try_from(previous.as_ref().map_or(0, |(_, _, _, count)| *count))?;
    if !generated::retry_allowed(same, count) {
        return Ok(None);
    }
    let last = previous
        .as_ref()
        .map(|(_, _, last, _)| last.parse::<u64>())
        .transpose()?
        .unwrap_or(0);
    Ok(Some((last, if same { count + 1 } else { 1 })))
}

pub(super) const EVERY_TASK: [&str; 3] = ["every task", "", "machine"];
const RETRY_SECONDS: i64 = 30;

pub(super) fn waiting(
    db: &rusqlite::Connection,
    start: [&str; 3],
) -> Result<Option<(i64, String)>> {
    if !db.table_exists(None, "start_waits")? {
        return Ok(None);
    }
    let row: Option<(i64, i64, String)> = db.query_row("SELECT deadline,unixepoch('now'),cause FROM start_waits WHERE task=?1 AND report=?2 AND trigger=?3", start, |r| Ok((r.get(0)?,r.get(1)?,r.get(2)?))).optional()?;
    match row {
        Some((deadline, now, cause))
            if !generated::retry_due(now.try_into()?, deadline.try_into()?) =>
        {
            let until = until_text(deadline);
            Ok(Some((
                deadline,
                format!("backoff until {until} UTC · {} after: {cause}", start[0]),
            )))
        }
        _ => Ok(None),
    }
}

pub(crate) fn until_text(deadline: i64) -> String {
    time::OffsetDateTime::from_unix_timestamp(deadline)
        .map(|t| {
            let (h, m, s) = t.to_hms();
            format!("{} {h:02}:{m:02}:{s:02}", t.date())
        })
        .unwrap_or_else(|_| deadline.to_string())
}

/// Only a definite failure with no held slot can refund the reservation. Record a bounded
/// backoff atomically with that refund; the monotonically increasing name is never reused.
pub(crate) fn failed_before_window(
    store: &Path,
    start: [&str; 3],
    name: &str,
    error: &StartFailure,
) -> Result<()> {
    let mut db = attempts_db(store)?;
    let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    let suffix = name
        .strip_prefix(&prefix(start[0]))
        .ok_or("Invalid attempt name")?;
    if tx.execute("UPDATE attempts SET count=count-1 WHERE task=?1 AND report=?2 AND trigger=?3 AND last=?4 AND count>0", params![start[0],start[1],start[2],suffix])? != 1 {
        return Err("Restart reservation changed before failure was recorded".into());
    }
    let [task, report, trigger] = if error.every_task { EVERY_TASK } else { start };
    let line = error.message.lines().next().unwrap_or_default();
    let cause: String = line.chars().take(200).collect();
    tx.execute("INSERT OR REPLACE INTO start_waits(task,report,trigger,deadline,cause) VALUES(?1,?2,?3,unixepoch('now')+?4,?5)", params![task,report,trigger,RETRY_SECONDS,cause])?;
    tx.commit()?;
    Ok(())
}

/// Reserve a monotonically numbered name before making any external request. The store keeps one
/// row per task: an interrupted launch consumes an attempt, and a changed basis resets the cap.
pub(crate) fn reserve(
    store: &Path,
    task: &str,
    report: &str,
    trigger: &str,
    generation: u64,
    sessions: &Value,
) -> Result<Option<String>> {
    let mut db = attempts_db(store)?;
    let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    let Some((last, next_count)) = next_attempt(&tx, task, report, trigger)? else {
        return Ok(None);
    };
    let prefix = prefix(task);
    let registered = sessions
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|s| s["id"].as_str())
        .filter_map(|name| {
            name.strip_prefix(&prefix)
                .and_then(|suffix| suffix.parse::<u64>().ok())
        })
        .max()
        .unwrap_or(0);
    let number = generation
        .max(last)
        .max(registered)
        .checked_add(1)
        .ok_or("Worker attempt numbers exhausted")?;
    tx.execute("INSERT INTO attempts(task,report,trigger,last,count) VALUES(?1,?2,?3,?4,?5) ON CONFLICT(task) DO UPDATE SET report=excluded.report,trigger=excluded.trigger,last=excluded.last,count=excluded.count", params![task,report,trigger,number.to_string(),i64::try_from(next_count)?])?;
    tx.commit()?;
    Ok(Some(format!("{prefix}{number}")))
}

const TICK: Duration = Duration::from_secs(2);
const REST: Duration = Duration::from_secs(60);

/// Runs one bounded pass. A lock also serializes manual invocations against the server clock.
pub fn tick(store: &Path, endpoint: &str, key: &Path, target: &str) -> Result<Option<Duration>> {
    tick_under(
        store,
        endpoint,
        key,
        target,
        super::machines::overloaded_now,
    )
}

pub(super) fn tick_under(
    store: &Path,
    endpoint: &str,
    key: &Path,
    target: &str,
    overloaded: impl Fn() -> bool,
) -> Result<Option<Duration>> {
    let lock = fs::File::create(store.join("worker-resume.lock"))?;
    if lock.try_lock().is_err() {
        return Ok(Some(TICK));
    }
    let db = storage::read_database(&store.join("journal.sqlite3"))?;
    let Some(main) = super::super::lifecycle::main_session(&db)? else {
        return Ok(Some(TICK));
    };
    let key = super::seat::seat_credential(store, key, &main)
        .ok_or("Worker resume credential must belong to the currently bound main; mint it with ac workspace key STORE and run it again")?;
    let view = client::json_call(endpoint, &key, client::RESUME, None)?;
    let tasks = view["journal"]["tasks"].as_array().ok_or("Missing tasks")?;
    let active = held()?;
    let mut problems = Vec::new();
    let mut attempted_pass = false;
    // Follow resumed workers at every phase, and finish the waiting worker before replacement.
    for (owner, task) in &active {
        let Some(task) = task else { continue };
        let is_auto = owner.starts_with(&prefix(task));
        if is_auto || waiting_owner(tasks, owner, task) {
            if !attempted_pass {
                // Make room for a first warning even when all fifty subjects were occupied.
                sweep::from_view(endpoint, &key, store, &view, std::time::Instant::now());
                attempted_pass = true;
            }
            let outcome = pass(
                store,
                endpoint,
                key.to_str().ok_or("Invalid credential path")?,
                owner,
            );
            match outcome {
                Ok(standing) if standing["act"] == "look" => problems.push(format!(
                    "{owner}: {}",
                    standing["says"]
                        .as_str()
                        .unwrap_or("worker needs attention")
                )),
                Ok(_) => (),
                Err(error) => problems.push(format!("{owner}: {error}")),
            }
        }
    }
    let mut rest = REST;
    // A hand-released last worker can leave a row even with no holders.
    if attempted_pass || sweep::may_have_worker_rows(&view) || sweep::has_retained(store) {
        sweep::sweep_ended(endpoint, &key, store);
        rest = TICK;
    }
    let allow_starts = !overloaded();
    if allow_starts {
        let active = held_all(store)?;
        let policy = super::machines::pull::policy(store)?;
        let decoded = prerequisites::decoded(tasks);
        let ledger = attempts_db(store)?;
        for task in tasks {
            let Some(id) = task["id"].as_str() else {
                continue;
            };
            if policy.tasks.contains_key(id) {
                rest = TICK;
                continue;
            }
            let Some(work) = asked(&db, task, &decoded, &main)? else {
                continue;
            };
            let old_owner = resume_unreachable::old_owner(task);
            let holder = |owner: &str, held_task: &Option<String>| {
                held_task.as_deref() == Some(id)
                    || owner.starts_with(&prefix(id))
                    || old_owner.as_deref() == Some(owner)
            };
            let mut ignored: Vec<String> = Vec::new();
            let mut any_held = active
                .iter()
                .any(|(owner, held_task)| holder(owner, held_task));
            if any_held
                && let Some(old) = old_owner.as_deref()
                && active
                    .iter()
                    .any(|(owner, held_task)| owner == old && holder(owner, held_task))
            {
                let base = super::reclaim::base().ok();
                let caps = base
                    .as_ref()
                    .and_then(|base| overlord::capabilities(base).ok());
                let panes = base.as_ref().and_then(|base| overlord::sessions(base).ok());
                if resume_unreachable::undeliverable(&view, old, caps.as_ref(), panes.as_deref()) {
                    ignored.push(old.to_owned());
                    any_held = active
                        .iter()
                        .any(|(owner, held_task)| holder(owner, held_task) && owner != old);
                }
            }
            if !generated::resume(true, true, any_held, false) {
                rest = TICK;
            } else {
                let Asked {
                    report,
                    generation,
                    commit,
                    ..
                } = work;
                let trigger = work.trigger.as_str();
                let wait = waiting(&ledger, EVERY_TASK)?;
                let wait =
                    wait.map_or_else(|| waiting(&ledger, [id, report, trigger]), |w| Ok(Some(w)))?;
                if let Some((deadline, _)) = wait {
                    rest = rest.min(until(deadline));
                    continue;
                }
                rest = TICK;
                let Some(name) =
                    reserve(store, id, report, trigger, generation, &view["sessions"])?
                else {
                    problems.push(format!(
                        "{id}: two restart attempts exhausted for this message"
                    ));
                    continue;
                };
                match start(
                    store,
                    endpoint,
                    [
                        key.to_str().ok_or("Invalid credential path")?,
                        &name,
                        id,
                        "",
                        target,
                    ],
                    true,
                    Some((report, trigger, commit)),
                    &ignored,
                ) {
                    Ok(_) => break,
                    Err(error) => {
                        if held()?.iter().all(|(owner, _)| owner != &name) {
                            failed_before_window(store, [id, report, trigger], &name, &error)?;
                        }
                        problems.push(format!("{id}: {error}"));
                    }
                }
            }
        }
    } else {
        rest = TICK;
        if let Err(error) = held_all(store) {
            problems.push(format!("held workers: {error}"));
        }
        if let Err(error) = super::machines::pull::policy(store) {
            problems.push(format!("worker-pull policy: {error}"));
        }
    }
    if !problems.is_empty() {
        return Err(format!("Worker supervisor needs attention: {}", problems.join("; ")).into());
    }
    Ok(Some(rest))
}

fn until(deadline: i64) -> Duration {
    let now = time::OffsetDateTime::now_utc().unix_timestamp();
    Duration::from_secs(u64::try_from(deadline - now).unwrap_or(0)).max(TICK)
}

pub fn configured(store: &Path, endpoint: &str) -> Result<Option<Duration>> {
    let Some(key) = std::env::var_os("AC_WORKER_RESUME_KEY").map(PathBuf::from) else {
        return Ok(Some(Duration::MAX));
    };
    let target = std::env::var("AC_WORKER_RESUME_TARGET")
        .map_err(|_| "Set AC_WORKER_RESUME_TARGET to an overlord pane")?;
    if target.is_empty() {
        return Err("AC_WORKER_RESUME_TARGET cannot be empty".into());
    }
    tick(store, endpoint, &key, &target)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn attempts_are_durable_bounded_and_advance_past_registered_names() {
        let dir = tempfile::tempdir().unwrap();
        let task = "sample-task";
        let prefix = prefix(task);
        let sessions = json!([{"id":format!("{prefix}9")}]);
        assert_eq!(
            reserve(dir.path(), task, "report", "message", 1, &sessions).unwrap(),
            Some(format!("{prefix}10"))
        );
        assert_eq!(
            reserve(dir.path(), task, "report", "message", 1, &sessions).unwrap(),
            Some(format!("{prefix}11"))
        );
        assert_eq!(
            reserve(dir.path(), task, "report", "message", 1, &sessions).unwrap(),
            None
        );
        let name = reserve(dir.path(), task, "report", "new-message", 1, &sessions)
            .unwrap()
            .unwrap();
        assert_eq!(name, format!("{prefix}12"));
        let db = attempts_db(dir.path()).unwrap();
        let wait = |start| waiting(&db, start).unwrap().map(|(_, reason)| reason);
        let start = [task, "report", "new-message"];
        let own = StartFailure::pre("Slot 1 could not be prepared\nSlot 2".into());
        failed_before_window(dir.path(), start, &name, &own).unwrap();
        let reason = wait(start).unwrap();
        assert!(
            reason.ends_with(" · sample-task after: Slot 1 could not be prepared"),
            "{reason}"
        );
        let others = [
            [task, "report", "message"],
            [task, "new-report", "new-message"],
            ["other", "", "seat"],
            EVERY_TASK,
        ];
        assert_eq!(
            others.map(wait),
            [None, None, None, None],
            "only that start waits"
        );

        let start = ["other", "", "seat"];
        let name = reserve(dir.path(), "other", "", "seat", 1, &sessions)
            .unwrap()
            .unwrap();
        let shared = StartFailure::every_task("No CLI");
        failed_before_window(dir.path(), start, &name, &shared).unwrap();
        assert_eq!((wait(start), wait(EVERY_TASK).is_some()), (None, true));
        assert_eq!(until_text(0), "1970-01-01 00:00:00");
    }
}
