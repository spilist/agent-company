//! Optional local supervisor for workers waiting on a newer main or commander message.
use super::{Result, StartFailure, client, generated, holdings, pass, sweep};
use crate::{
    journal::{prerequisites, types::Task},
    slots, storage,
    workspace::{authority, landing::share, threads},
};
use rusqlite::{OptionalExtension, params};
use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
    time::Duration,
};

mod asked;
pub(crate) use asked::valid_trigger;
pub(super) use asked::{asked, sortie_owner, waiting_owner};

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
pub(super) fn tick(store: &Path, endpoint: &str, key: &Path) -> Result<Option<Duration>> {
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
    let active = held_all(store)?;
    let decoded = prerequisites::decoded(tasks);
    for task in tasks {
        let (Some(id), Some(work)) = (task["id"].as_str(), asked(&db, task, &decoded, &main)?)
        else {
            continue;
        };
        match return_answered((store, &db, &active), endpoint, &key, task, &work) {
            Ok(next) => rest = rest.min(next),
            Err(error) => problems.push(format!("{id}: {error}")),
        }
    }
    if !problems.is_empty() {
        return Err(format!("Worker supervisor needs attention: {}", problems.join("; ")).into());
    }
    Ok(Some(rest))
}

fn until(deadline: i64) -> Duration {
    let left = deadline - time::OffsetDateTime::now_utc().unix_timestamp();
    Duration::from_secs(u64::try_from(left).unwrap_or(0)).max(TICK)
}

type Held = [(String, Option<String>)];

/// Why the task stays with its session: a slot still holds it, or that session wakes by itself.
fn kept(db: &rusqlite::Connection, held: &Held, task: &Value) -> Result<Option<Duration>> {
    let id = task["id"].as_str().ok_or("Missing task")?;
    let owner = sortie_owner(task).unwrap_or_default();
    let any_held = already_held(held, id, true) || held.iter().any(|(o, _)| o == owner);
    if !generated::resume(true, true, any_held, false) {
        return Ok(Some(TICK));
    }
    let standing = super::selection::company_work(&authority::held_by(db, owner)?, owner);
    Ok((standing && task["state"]["phase"] == "waiting").then_some(REST))
}

fn return_answered(
    (store, db, active): (&Path, &rusqlite::Connection, &Held),
    endpoint: &str,
    key: &Path,
    task: &Value,
    work: &asked::Asked,
) -> Result<Duration> {
    if let Some(rest) = kept(db, active, task)? {
        return Ok(rest);
    }
    let id = task["id"].as_str().ok_or("Missing task")?;
    let saved: Task = serde_json::from_value(task.clone())?;
    if let Some(commit) = saved.saved_commit() {
        let start = [id, work.report, &work.trigger];
        let ledger = attempts_db(store)?;
        if let Some((deadline, _)) = waiting(&ledger, start)? {
            return Ok(until(deadline));
        }
        ledger.execute("INSERT OR REPLACE INTO start_waits VALUES(?1,?2,?3,unixepoch('now')+?4,'checking the saved commit')", params![start[0],start[1],start[2],RETRY_SECONDS])?;
        let slug = crate::workspace::landing::supervisor::task_repository(db, task)?;
        let checkout = crate::workspace::repositories::checkout(&slug)
            .ok_or_else(|| format!("This machine has no checkout for repository {slug}"))?;
        if !share::on_origin(&checkout, commit)? {
            let phase = task["state"]["phase"].as_str().unwrap_or_default();
            let digest = storage::digest(format!("{}:{commit}", work.report).as_bytes());
            let body = format!(
                "This task stays {phase}: its saved commit {commit} is not on origin, so another machine cannot continue it. Push that commit to a worker/ branch and answer again, or revise the task to start over."
            );
            let told = json!({"key": format!("unpushed-{}", &digest[..32]), "command": {"operation": "comment", "thread": id, "body": body}});
            client::json_call(endpoint, key, "commands", Some(&told))?;
            return Ok(Duration::from_secs(RETRY_SECONDS.unsigned_abs()));
        }
    }
    let _launch = serialize_launches(store)?;
    if let Some(rest) = kept(db, &held_all(store)?, task)? {
        return Ok(rest);
    }
    let thread = json!(threads::some(db, &[id.to_owned()])?);
    let thread = thread.get(0).ok_or("Missing task thread")?;
    let (report, trigger) = (work.report, &work.trigger);
    let digest = storage::digest(format!("{report}:{trigger}").as_bytes());
    let request = json!({"key": format!("return-{}", &digest[..32]), "command": {
        "operation": "assign", "thread": id, "generation": thread["generation"],
        "expected": thread["basis"]["task"]["expected"], "session": null,
        "reason": "The wait or repair was answered; returning the task to ready",
        "resume_report": report, "resume_trigger": trigger}});
    client::json_call(endpoint, key, "commands", Some(&request))?;
    Ok(TICK)
}

pub fn configured(store: &Path, endpoint: &str) -> Result<Option<Duration>> {
    let Some(key) = std::env::var_os("AC_WORKER_RESUME_KEY").map(PathBuf::from) else {
        return Ok(Some(Duration::MAX));
    };
    tick(store, endpoint, &key)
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
