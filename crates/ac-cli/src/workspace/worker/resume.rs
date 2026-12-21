//! Optional local supervisor for workers waiting on a newer main or commander message.
use super::{Result, client, generated, holdings, pass, resume_unreachable, start, sweep};
use crate::{slots, storage, workspace::delivery::overlord};
use rusqlite::{OptionalExtension, params};
use serde_json::Value;
use std::{
    fs,
    path::{Path, PathBuf},
    time::Duration,
};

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

pub(super) const AUTOMATIC: &str = "ar-";

pub(crate) fn prefix(task: &str) -> String {
    format!("{AUTOMATIC}{}-", &storage::digest(task.as_bytes())[..16])
}

pub(super) fn serialize_launches(store: &Path) -> Result<fs::File> {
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

fn attempts_db(store: &Path) -> Result<rusqlite::Connection> {
    let db = rusqlite::Connection::open(store.join("worker-resume.sqlite"))?;
    db.busy_timeout(Duration::from_secs(5))?;
    db.execute_batch("CREATE TABLE IF NOT EXISTS attempts(task TEXT PRIMARY KEY,report TEXT NOT NULL,trigger TEXT NOT NULL,last TEXT NOT NULL,count INTEGER NOT NULL) STRICT; CREATE TABLE IF NOT EXISTS retry_after(task TEXT PRIMARY KEY,report TEXT NOT NULL,trigger TEXT NOT NULL,deadline INTEGER NOT NULL,failures INTEGER NOT NULL) STRICT;")?;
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

pub(crate) fn pending_deadline(
    store: &Path,
    task: &str,
    report: &str,
    trigger: &str,
) -> Result<Option<i64>> {
    let db = attempts_db(store)?;
    let row: Option<(i64, i64)> = db.query_row("SELECT deadline,unixepoch('now') FROM retry_after WHERE task=?1 AND report=?2 AND trigger=?3", params![task,report,trigger], |r| Ok((r.get(0)?,r.get(1)?))).optional()?;
    match row {
        Some((deadline, now)) if !generated::retry_due(now.try_into()?, deadline.try_into()?) => {
            Ok(Some(deadline))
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
    task: &str,
    report: &str,
    trigger: &str,
    name: &str,
) -> Result<()> {
    let mut db = attempts_db(store)?;
    let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    let suffix = name
        .strip_prefix(&prefix(task))
        .ok_or("Invalid attempt name")?;
    if tx.execute("UPDATE attempts SET count=count-1 WHERE task=?1 AND report=?2 AND trigger=?3 AND last=?4 AND count>0", params![task,report,trigger,suffix])? != 1 {
        return Err("Restart reservation changed before failure was recorded".into());
    }
    let old: Option<i64> = tx
        .query_row(
            "SELECT failures FROM retry_after WHERE task=?1 AND report=?2 AND trigger=?3",
            params![task, report, trigger],
            |r| r.get(0),
        )
        .optional()?;
    let failures = u64::try_from(old.unwrap_or(0))?.saturating_add(1).min(2);
    let delay = i64::try_from(generated::retry_delay(failures))?;
    tx.execute("INSERT INTO retry_after(task,report,trigger,deadline,failures) VALUES(?1,?2,?3,unixepoch('now')+?4,?5) ON CONFLICT(task) DO UPDATE SET report=excluded.report,trigger=excluded.trigger,deadline=excluded.deadline,failures=excluded.failures", params![task,report,trigger,delay,i64::try_from(failures)?])?;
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

/// Requests share one sequence, unlike timestamps, even when both arrive in the same millisecond.
fn newer(
    db: &rusqlite::Connection,
    task: &str,
    report: &str,
    main: &str,
    repair: bool,
) -> Result<Option<String>> {
    let Some(key) = report.strip_prefix("ws-") else {
        return Ok(None);
    };
    let operation = if repair { "report" } else { "wait" };
    let sequence: Option<i64> = db.query_row("SELECT sequence FROM workspace_requests WHERE key=?1 AND json_extract(request,'$.command.operation')=?2", params![key,operation], |r| r.get(0)).optional()?;
    let Some(sequence) = sequence else {
        return Ok(None);
    };
    let required = repair.then(|| repair_key(task, report));
    Ok(db.query_row("SELECT c.id FROM workspace_comments c JOIN workspace_requests r ON r.key=c.id WHERE c.thread=?1 AND (c.actor='commander' OR c.actor=?2) AND r.sequence>?3 AND (?4 IS NULL OR c.id=?4) ORDER BY r.sequence DESC LIMIT 1", params![task, main, sequence, required], |r| r.get(0)).optional()?)
}

/// A message may restart a waiting task only when its latest wait is prose and every earlier wait
/// of its sortie that names prerequisites in `after` is accepted at its recorded revision: such a
/// hold is released by acceptance alone, and the restart's revision would otherwise clear it.
pub(crate) fn message_restartable(
    task: &crate::journal::types::Task,
    lookup: impl Fn(&str) -> Option<(crate::journal::generated::Phase, u64)>,
) -> bool {
    use crate::journal::prerequisites;
    prerequisites::current_wait(task).is_some_and(|w| w.after.is_empty())
        && prerequisites::unheld(task, lookup)
}

/// `message_restartable` against the committed journal, for the restart assignment's guard.
/// `valid_trigger` stays provenance only, so displaced-restart cleanup still proves its trigger
/// after the task left the waiting phase.
/// Bound: a hold's prerequisite revised between launch and assignment refuses the assignment
/// while the task stays waiting, the same as an owner's re-wait in that window. Displaced cleanup
/// (`generated::idle`) covers only idle phases, so such a keyless attempt keeps its slot until main
/// acts on the supervisor's refusal; extending cleanup to a still-waiting task is a model change.
pub(crate) fn restartable_now(
    db: &rusqlite::Connection,
    task: &crate::journal::types::Task,
) -> Result<bool> {
    let mut states = std::collections::HashMap::new();
    for p in crate::journal::prerequisites::holds(task).flat_map(|w| &w.after) {
        let found: Vec<crate::journal::types::Task> =
            crate::journal::store::query(db, "SELECT document FROM tasks WHERE id=?1", [&p.task])?;
        states.insert(
            p.task.as_str(),
            found.first().map(|t| (t.state.phase, t.state.revision)),
        );
    }
    Ok(message_restartable(task, |id| {
        states.get(id).copied().flatten()
    }))
}

pub(crate) fn valid_trigger(
    db: &rusqlite::Connection,
    task: &str,
    report: &str,
    trigger: &str,
) -> Result<bool> {
    let Some(main) = super::super::lifecycle::main_session(db)? else {
        return Ok(false);
    };
    let Some(key) = report.strip_prefix("ws-") else {
        return Ok(false);
    };
    let repair = trigger == repair_key(task, report);
    let operation = if repair { "report" } else { "wait" };
    Ok(db.query_row("SELECT EXISTS(SELECT 1 FROM workspace_requests w JOIN workspace_comments c ON c.id=?2 JOIN workspace_requests r ON r.key=c.id WHERE w.key=?1 AND json_extract(w.request,'$.command.operation')=?5 AND c.thread=?3 AND (c.actor='commander' OR c.actor=?4) AND r.sequence>w.sequence AND (?5='report' OR json_array_length(w.request,'$.command.after') IS NULL OR json_array_length(w.request,'$.command.after')=0))", params![key, trigger, task, main, operation], |r| r.get(0))?)
}

/// Runs one bounded pass. A lock also serializes manual invocations against the server clock.
pub fn tick(store: &Path, endpoint: &str, key: &Path, target: &str) -> Result<Option<Duration>> {
    let lock = fs::File::create(store.join("worker-resume.lock"))?;
    if lock.try_lock().is_err() {
        return Ok(Some(Duration::from_secs(2)));
    }
    let db = storage::read_database(&store.join("journal.sqlite3"))?;
    let Some(main) = super::super::lifecycle::main_session(&db)? else {
        return Ok(Some(Duration::from_secs(2)));
    };
    let key = super::seat::seat_credential(store, key, &main)
        .ok_or("Worker resume credential must belong to the currently bound main; mint it with ac workspace key STORE and run it again")?;
    let view = client::json_call(endpoint, &key, "state", None)?;
    let tasks = view["journal"]["tasks"].as_array().ok_or("Missing tasks")?;
    let active = held()?;
    let mut problems = Vec::new();
    let mut attempted_pass = false;
    // Follow resumed workers at every phase, and finish the waiting worker before replacement.
    for (owner, task) in &active {
        let Some(task) = task else { continue };
        let is_auto = owner.starts_with(&prefix(task));
        let waiting_owner = tasks
            .iter()
            .find(|t| {
                t["id"] == *task
                    && (t["state"]["phase"] == "waiting" || t["state"]["phase"] == "reported")
            })
            .and_then(|t| {
                t["sorties"]
                    .as_array()
                    .and_then(|s| s.iter().find(|s| s["id"] == t["current_sortie"]))
            })
            .is_some_and(|s| s["owner"] == *owner);
        if is_auto || waiting_owner {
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
    // A hand-released last worker can leave a row even with no holders.
    if attempted_pass || sweep::may_have_worker_rows(&view) || sweep::has_retained(store) {
        sweep::sweep_ended(endpoint, &key, store);
    }
    let allow_starts = !super::machines::overloaded_now();
    if allow_starts {
        let active = held_all(store)?;
        let policy = super::machines::pull::policy(store)?;
        for task in tasks {
            let Some(id) = task["id"].as_str() else {
                continue;
            };
            if policy.tasks.contains_key(id) {
                continue;
            }
            let Some(report) = task["latest_report"].as_str() else {
                continue;
            };
            let Some(generation) = task["state"]["generation"].as_u64() else {
                continue;
            };
            let current = |id: &str| {
                let t = tasks.iter().find(|t| t["id"] == id)?;
                Some((
                    serde_json::from_value(t["state"]["phase"].clone()).ok()?,
                    t["state"]["revision"].as_u64()?,
                ))
            };
            let waiting = serde_json::from_value::<crate::journal::types::Task>(task.clone())
                .is_ok_and(|t| message_restartable(&t, current));
            let repair = task["state"]["phase"] == "reported";
            let commit = task["reports"]
                .as_array()
                .and_then(|reports| reports.iter().find(|r| r["id"] == report))
                .and_then(|r| r["commit"].as_str());
            let eligible = waiting || (repair && commit.is_some());
            let message = if eligible {
                newer(&db, id, report, &main, repair)?
            } else {
                None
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
            if eligible
                && message.is_some()
                && any_held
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
            if generated::resume(eligible, message.is_some(), any_held, false) {
                let trigger = message.as_deref().ok_or("Missing restart trigger")?;
                if pending_deadline(store, id, report, trigger)?.is_some() {
                    continue;
                }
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
                            failed_before_window(store, id, report, trigger, &name)?;
                        }
                        problems.push(format!("{id}: {error}"));
                    }
                }
            }
        }
    } else {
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
    Ok(Some(Duration::from_secs(2)))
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
        // Extend only a future deadline, using the insert's own SQLite clock.
        db.execute_batch(
            "CREATE TRIGGER extend_wait AFTER INSERT ON retry_after
             WHEN NEW.deadline > unixepoch('now') BEGIN
               UPDATE retry_after SET deadline=deadline+3600 WHERE task=NEW.task;
             END;",
        )
        .unwrap();
        failed_before_window(dir.path(), task, "report", "new-message", &name).unwrap();
        let pending = |trigger| pending_deadline(dir.path(), task, "report", trigger).unwrap();
        assert_eq!(pending("message"), None);
        let deadline: i64 = db
            .query_row(
                "SELECT deadline FROM retry_after WHERE task=?1",
                [task],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(pending("new-message"), Some(deadline));
        assert_eq!(until_text(0), "1970-01-01 00:00:00");
    }
}
