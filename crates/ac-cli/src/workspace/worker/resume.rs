//! Optional local supervisor for workers waiting on a newer main or commander message.
use super::{Result, client, generated, pass, start, sweep};
use crate::{slots, storage};
use rusqlite::{OptionalExtension, params};
use serde_json::Value;
use std::{
    fs,
    path::{Path, PathBuf},
    time::Duration,
};

pub(crate) fn held() -> Result<Vec<(String, Option<String>)>> {
    let list = slots::list()?;
    let mut found = Vec::new();
    for slot in list["slots"].as_array().into_iter().flatten() {
        let (Some(owner), Some(tree)) = (slot["owner"].as_str(), slot["tree"].as_str()) else {
            continue;
        };
        let record = fs::read(super::window::control(Path::new(tree))?.join("worker.json"));
        let task = record
            .ok()
            .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
            .and_then(|record| record["task"].as_str().map(str::to_owned));
        found.push((owner.to_owned(), task));
    }
    Ok(found)
}

/// Local slots and open peer reservations: every starter on the controller must see both.
pub(crate) fn held_all(store: &Path) -> Result<Vec<(String, Option<String>)>> {
    let mut all = held()?;
    let peers = super::machines::host::open(store)?;
    all.extend(peers.into_iter().map(|row| (row.name, Some(row.task))));
    Ok(all)
}

pub(crate) fn prefix(task: &str) -> String {
    format!("ar-{}-", &storage::digest(task.as_bytes())[..16])
}

pub(super) fn serialize_launches(store: &Path) -> Result<fs::File> {
    let lock = fs::File::create(store.join("worker-launch.lock"))?;
    lock.lock()?;
    Ok(lock)
}

/// Include a partially recorded automatic start when looking for a collision.
pub(super) fn already_held(held: &[(String, Option<String>)], task: &str, automatic: bool) -> bool {
    let prefix = prefix(task);
    held.iter().any(|(owner, held_task)| {
        owner.starts_with(&prefix) || (automatic && held_task.as_deref() == Some(task))
    })
}

pub(super) fn launch_lock(store: &Path, task: &str, automatic: bool) -> Result<fs::File> {
    let lock = serialize_launches(store)?;
    if already_held(&held_all(store)?, task, automatic) {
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

pub(crate) fn due(store: &Path, task: &str, report: &str, trigger: &str) -> Result<bool> {
    let db = attempts_db(store)?;
    let row: Option<(i64, i64)> = db.query_row("SELECT deadline,unixepoch('now') FROM retry_after WHERE task=?1 AND report=?2 AND trigger=?3", params![task,report,trigger], |r| Ok((r.get(0)?,r.get(1)?))).optional()?;
    row.map_or(Ok(true), |(deadline, now)| {
        Ok(generated::retry_due(
            u64::try_from(now)?,
            u64::try_from(deadline)?,
        ))
    })
}

pub(crate) fn due_deadline(
    store: &Path,
    task: &str,
    report: &str,
    trigger: &str,
) -> Result<Option<i64>> {
    let db = attempts_db(store)?;
    let row: Option<(i64, i64)> = db.query_row("SELECT deadline,unixepoch('now') FROM retry_after WHERE task=?1 AND report=?2 AND trigger=?3", params![task,report,trigger], |r| Ok((r.get(0)?,r.get(1)?))).optional()?;
    match row {
        Some((deadline, now)) if deadline > now => Ok(Some(deadline)),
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

pub(crate) fn backoff_reason(store: &Path, task: &str, report: &str, trigger: &str) -> String {
    match due_deadline(store, task, report, trigger) {
        Ok(Some(deadline)) => format!("backoff until {}", until_text(deadline)),
        _ => "backoff".to_owned(),
    }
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
    Ok(db.query_row("SELECT EXISTS(SELECT 1 FROM workspace_requests w JOIN workspace_comments c ON c.id=?2 JOIN workspace_requests r ON r.key=c.id WHERE w.key=?1 AND json_extract(w.request,'$.command.operation')=?5 AND c.thread=?3 AND (c.actor='commander' OR c.actor=?4) AND r.sequence>w.sequence)", params![key, trigger, task, main, operation], |r| r.get(0))?)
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
            attempted_pass = true;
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
    if attempted_pass || sweep::may_have_worker_rows(&view) {
        sweep::sweep_ended(endpoint, &key);
    }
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
        let waiting = task["state"]["phase"] == "waiting";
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
        let old_owner = task["sorties"]
            .as_array()
            .and_then(|s| s.iter().find(|s| s["id"] == task["current_sortie"]))
            .and_then(|s| s["owner"].as_str());
        let any_held = active.iter().any(|(owner, held_task)| {
            held_task.as_deref() == Some(id)
                || owner.starts_with(&prefix(id))
                || old_owner == Some(owner)
        });
        if generated::resume(eligible, message.is_some(), any_held, false) {
            let trigger = message.as_deref().ok_or("Missing restart trigger")?;
            if !due(store, id, report, trigger)? {
                continue;
            }
            let Some(name) = reserve(store, id, report, trigger, generation, &view["sessions"])?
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
        assert_eq!(
            reserve(dir.path(), task, "report", "new-message", 1, &sessions).unwrap(),
            Some(format!("{prefix}12"))
        );
    }

    #[test]
    fn backoff_reason_names_the_deadline_and_until_text_renders_utc() {
        assert_eq!(until_text(0), "1970-01-01 00:00:00");
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(
            backoff_reason(dir.path(), "sample-task", "report", "message"),
            "backoff"
        );
        assert!(
            due_deadline(dir.path(), "sample-task", "report", "message")
                .unwrap()
                .is_none()
        );
        let prefix = prefix("sample-task");
        let sessions = json!([{"id": format!("{prefix}9")}]);
        let name = reserve(dir.path(), "sample-task", "report", "message", 1, &sessions)
            .unwrap()
            .unwrap();
        failed_before_window(dir.path(), "sample-task", "report", "message", &name).unwrap();
        assert!(!due(dir.path(), "sample-task", "report", "message").unwrap());
        assert!(
            due_deadline(dir.path(), "sample-task", "report", "message")
                .unwrap()
                .is_some()
        );
        let reason = backoff_reason(dir.path(), "sample-task", "report", "message");
        assert!(reason.starts_with("backoff until "), "{reason}");
    }
}
