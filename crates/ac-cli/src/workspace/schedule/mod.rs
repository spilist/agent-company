pub mod generated;
pub(super) mod goal_check;
mod goal_check_types;
mod observed;
pub(super) mod premortem;
pub use goal_check::GoalCheck;
use premortem::DEVICE;
#[test]
fn every_translated_rule_matches_its_lean_definition_on_every_sample() {
    crate::test_lean::compare("workspace/schedule", &[("schedule", generated::rule)]);
}

use super::Result;
use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;
use std::{path::Path, time::Duration};

/// One periodic device as the company index shows it: its next due, its last run, and
/// whether a run started but never finished.
#[derive(Debug, Serialize)]
pub struct ScheduleView {
    pub device: String,
    pub interval_seconds: u64,
    pub next_due_at: String,
    pub last_started_at: Option<String>,
    pub last_finished_at: Option<String>,
    /// `uncertain` when a run is dangling, `waiting` otherwise.
    pub status: &'static str,
    pub last_result: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub premortem: Option<serde_json::Value>,
}

fn rows(db: &Connection) -> Result<Vec<(String, i64, i64)>> {
    Ok(db
        .prepare("SELECT device,interval_seconds,next_due_at FROM workspace_schedules")?
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?
        .collect::<rusqlite::Result<_>>()?)
}

fn dangling(db: &Connection, device: &str) -> Result<bool> {
    Ok(db
        .query_row(
            "SELECT 1 FROM workspace_schedule_runs WHERE device=?1 AND finished_at IS NULL LIMIT 1",
            [device],
            |row| row.get::<_, i64>(0),
        )
        .optional()?
        .is_some())
}

fn seconds(value: i64) -> u64 {
    u64::try_from(value.max(0)).unwrap_or(0)
}

/// Whether a device starts now. Only a due device reads its run history.
fn starts(db: &Connection, now: u64, device: &str, next: i64) -> Result<bool> {
    let due = generated::due(now, seconds(next));
    Ok(generated::act(due, due && dangling(db, device)?) == generated::Action::Start)
}

struct Started {
    device: String,
    due_at: i64,
    interval: u64,
}

fn start_due(db: &Connection, now: u64) -> Result<Vec<Started>> {
    let mut started = Vec::new();
    for (device, interval, next) in rows(db)? {
        if !starts(db, now, &device, next)? {
            continue;
        }
        let interval = seconds(interval);
        let inserted = db.execute(
            "INSERT OR IGNORE INTO workspace_schedule_runs(device,due_at,started_at) VALUES (?1,?2,?3)",
            params![device, next, i64::try_from(now)?],
        )?;
        if inserted == 0 {
            // A duplicate record of an already-recorded due creates no second run.
            // When that run finished, the due is consumed and the next due advances.
            let finished: Option<i64> = db
                .query_row(
                    "SELECT finished_at FROM workspace_schedule_runs WHERE device=?1 AND due_at=?2",
                    params![device, next],
                    |row| row.get(0),
                )
                .optional()?
                .flatten();
            if finished.is_some() {
                let advance = generated::next_due(now, interval);
                db.execute(
                    "UPDATE workspace_schedules SET next_due_at=?3 WHERE device=?1 AND next_due_at=?2",
                    params![device, next, i64::try_from(advance)?],
                )?;
            }
            continue;
        }
        db.execute(
            "UPDATE workspace_schedules SET last_started_at=?2 WHERE device=?1",
            params![device, i64::try_from(now)?],
        )?;
        started.push(Started {
            device,
            due_at: next,
            interval,
        });
    }
    Ok(started)
}

fn finish_due(
    db: &Connection,
    root: &Path,
    now: u64,
    started: &Started,
    failure: &mut Option<String>,
) -> Result<()> {
    let (summary, result) = if started.device == DEVICE {
        db.execute_batch("SAVEPOINT premortem_sample")?;
        match premortem::sample(db, root, now) {
            Ok(sample) => {
                db.execute_batch("RELEASE premortem_sample")?;
                sample
            }
            Err(error) => {
                db.execute_batch("ROLLBACK TO premortem_sample; RELEASE premortem_sample")?;
                let message = error.to_string();
                if failure.is_none() {
                    *failure = Some(message.clone());
                }
                premortem::failure(&message)
            }
        }
    } else {
        ("ok".to_owned(), "ok".to_owned())
    };
    let advance = generated::next_due(now, started.interval);
    db.execute(
        "UPDATE workspace_schedules SET next_due_at=?2,last_finished_at=?3,last_result=?4 WHERE device=?1",
        params![
            started.device,
            i64::try_from(advance)?,
            i64::try_from(now)?,
            summary
        ],
    )?;
    db.execute(
        "UPDATE workspace_schedule_runs SET finished_at=?3,result=?4 WHERE device=?1 AND due_at=?2",
        params![started.device, started.due_at, i64::try_from(now)?, result],
    )?;
    Ok(())
}

/// None when a device starts now, otherwise the rest until the next due. A due device
/// whose run dangles never starts, so it ends no rest; a journal change, which the clock
/// watches, can.
fn rest(db: &Connection, now: u64, devices: &[(String, i64, i64)]) -> Result<Option<Duration>> {
    let mut rest = Duration::MAX;
    for (device, _, next) in devices {
        if starts(db, now, device, *next)? {
            return Ok(None);
        }
        if !generated::due(now, seconds(*next)) {
            rest = rest.min(Duration::from_secs(seconds(*next) - now));
        }
    }
    Ok(Some(rest))
}

// No polling or schedule row per promise. Recheck the earliest open deadline
// inside the write transaction, including after a restart or an earlier resolution.
fn next_promise(db: &Connection) -> Result<Option<(String, u64)>> {
    Ok(db
        .query_row(
            "SELECT id,unixepoch(deadline) FROM workspace_promises
        WHERE outcome_kind IS NULL AND resolution IS NULL AND notified_at IS NULL
        ORDER BY deadline,id LIMIT 1",
            [],
            |r| Ok((r.get(0)?, seconds(r.get(1)?))),
        )
        .optional()?)
}

/// The controller's clock for schedules: a due and unstarted device fires once, a
/// dangling one stays visible as uncertain. Only a due device or unbound promise needs a write after registration.
pub fn tick(root: &Path) -> Result<Option<Duration>> {
    let path = root.join("journal.sqlite3");
    {
        let db = crate::storage::read_database(&path)?;
        let now = seconds(db.query_row("SELECT unixepoch('now')", [], |row| row.get(0))?);
        let devices = rows(&db)?;
        if devices.iter().any(|(device, ..)| device == DEVICE)
            && let Some(rest) = rest(&db, now, &devices)?
        {
            match next_promise(&db)? {
                None => return Ok(Some(rest)),
                Some((_, deadline))
                    if !super::promise_generated::promise_overdue(true, deadline, now) =>
                {
                    return Ok(Some(rest.min(Duration::from_secs(deadline - now + 1))));
                }
                _ => {}
            }
        }
    }
    let mut db = crate::storage::database(&path)?;
    let (now, started) = {
        let tx = crate::journal::store::begin(&mut db)?;
        let at: i64 = tx.query_row("SELECT unixepoch('now')", [], |row| row.get(0))?;
        tx.execute(
            "INSERT OR IGNORE INTO workspace_schedules(device,interval_seconds,next_due_at) VALUES(?1,?2,?3+?2)",
            params![DEVICE, i64::try_from(generated::period())?, at],
        )?;
        let now = seconds(at);
        let started = start_due(&tx, now)?;
        tx.commit()?;
        (now, started)
    };
    let mut failure = None;
    for started in &started {
        let result = (|| -> Result<()> {
            let tx = crate::journal::store::begin(&mut db)?;
            finish_due(&tx, root, now, started, &mut failure)?;
            tx.commit()?;
            Ok(())
        })();
        if let Err(error) = result
            && failure.is_none()
        {
            failure = Some(error.to_string());
        }
    }
    {
        let tx = crate::journal::store::begin(&mut db)?;
        if let Some((id, deadline)) = next_promise(&tx)?
            && super::promise_generated::promise_overdue(true, deadline, now)
        {
            let at: String =
                tx.query_row("SELECT strftime('%Y-%m-%dT%H:%M:%fZ','now')", [], |r| {
                    r.get(0)
                })?;
            // Use the permanent comment sequence for revalidation. A random suffix
            // prevents an unrelated request key from blocking the schedule transaction.
            let notice: Option<(String, String)> = tx
                .query_row(
                    "SELECT c.thread,'promise-due-'||c.sequence||'-'||hex(randomblob(16))
                 FROM workspace_comments c JOIN workspace_threads t ON t.id=c.thread
                 WHERE c.id=?1 AND json_extract(c.source,'$.record.main')=1 AND t.target_key='main'",
                    [&id],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()?;
            if let Some((thread, key)) = notice {
                let body = format!(
                    "Promise {id} is overdue. Check the original request and any corrections. Link remaining work or resolve the promise with evidence."
                );
                super::retro::post(&tx, &key, &thread, &body, &at)?;
            }
            tx.execute(
                "UPDATE workspace_promises SET notified_at=?1 WHERE id=?2",
                params![at, id],
            )?;
        }
        tx.commit()?;
    }
    if let Some(error) = failure {
        return Err(error.into());
    }
    Ok(None)
}

/// Every registered device, uncertain ones first, for the company index.
pub fn project(db: &Connection, show_premortem: bool) -> Result<Vec<ScheduleView>> {
    let mut views = db
        .prepare("SELECT s.device,s.interval_seconds,strftime('%Y-%m-%dT%H:%M:%SZ',s.next_due_at,'unixepoch'),strftime('%Y-%m-%dT%H:%M:%SZ',s.last_started_at,'unixepoch'),strftime('%Y-%m-%dT%H:%M:%SZ',s.last_finished_at,'unixepoch'),s.last_result,EXISTS(SELECT 1 FROM workspace_schedule_runs r WHERE r.device=s.device AND r.finished_at IS NULL) FROM workspace_schedules s ORDER BY 7 DESC,s.device")?
        .query_map([], |row| {
            let pending: bool = row.get(6)?;
            Ok(ScheduleView {
                device: row.get(0)?,
                interval_seconds: u64::try_from(row.get::<_, i64>(1)?.max(0)).unwrap_or(0),
                next_due_at: row.get(2)?,
                last_started_at: row.get(3)?,
                last_finished_at: row.get(4)?,
                status: if generated::uncertain(pending) {
                    "uncertain"
                } else {
                    "waiting"
                },
                last_result: row.get(5)?,
                premortem: None,
            })
        })?
        .collect::<rusqlite::Result<Vec<ScheduleView>>>()?;
    let attempt = premortem::latest_attempt(db)?;
    let pending = dangling(db, DEVICE)?;
    if let Some(view) = views.iter_mut().find(|v| v.device == DEVICE) {
        match (pending, attempt) {
            (true, _) | (_, premortem::Latest::Failed) => {
                view.status = "uncertain";
                if show_premortem {
                    view.premortem = None;
                }
            }
            (false, premortem::Latest::Sample(sample)) => {
                if show_premortem {
                    view.premortem = Some(sample);
                }
            }
            (false, premortem::Latest::None) => {
                if show_premortem {
                    view.premortem = None;
                    if view.last_result.is_some() {
                        view.last_result = Some("No goal evidence".into());
                    }
                }
            }
        }
    }
    Ok(views)
}

#[test]
fn a_due_device_whose_run_dangles_ends_no_rest() {
    let db = Connection::open_in_memory().unwrap();
    db.execute_batch(include_str!("schema.sql")).unwrap();
    db.execute_batch("INSERT INTO workspace_schedules VALUES ('held',60,900,NULL,NULL,NULL); INSERT INTO workspace_schedule_runs VALUES ('held',900,900,NULL,NULL)").unwrap();
    let devices = [("held", 900), ("soon", 1060), (DEVICE, 4600)]
        .map(|(name, next)| (name.to_owned(), 60, next));
    assert_eq!(
        rest(&db, 1000, &devices).unwrap(),
        Some(Duration::from_secs(60))
    );
    // Before any due neither rows nor rest reads run history: this store has no run table.
    let bare = Connection::open_in_memory().unwrap();
    bare.execute_batch(include_str!("schema.sql")).unwrap();
    bare.execute_batch("DROP TABLE workspace_schedule_runs; INSERT INTO workspace_schedules VALUES ('soon',60,1060,NULL,NULL,NULL)").unwrap();
    assert_eq!(
        rest(&bare, 1000, &rows(&bare).unwrap()).unwrap(),
        Some(Duration::from_secs(60))
    );
}
