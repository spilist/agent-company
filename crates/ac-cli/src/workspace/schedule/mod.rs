pub mod generated;
pub(super) mod premortem;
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

/// Fires every due device without a dangling run, once per due time. A dangling run is
/// never refired; a duplicate record of an already-recorded due creates no second run.
fn run_due(db: &Connection, root: &Path, now: u64) -> Result<()> {
    for (device, interval, next) in rows(db)? {
        let interval = u64::try_from(interval.max(0)).unwrap_or(0);
        if !generated::due(now, u64::try_from(next.max(0)).unwrap_or(0)) {
            continue;
        }
        if generated::act(true, dangling(db, &device)?) != generated::Action::Start {
            continue;
        }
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
        let advance = generated::next_due(now, interval);
        let (summary, result) = if device == DEVICE {
            premortem::sample(db, root, now)?
        } else {
            ("ok".to_owned(), "ok".to_owned())
        };
        db.execute(
            "UPDATE workspace_schedules SET last_started_at=?2,next_due_at=?3,last_finished_at=?2,last_result=?4 WHERE device=?1",
            params![device, i64::try_from(now)?, i64::try_from(advance)?, summary],
        )?;
        db.execute(
            "UPDATE workspace_schedule_runs SET finished_at=?3,result=?4 WHERE device=?1 AND due_at=?2",
            params![device, next, i64::try_from(now)?,result],
        )?;
    }
    Ok(())
}

fn due_any(db: &Connection, now: u64) -> Result<bool> {
    for (device, _, next) in rows(db)? {
        if generated::due(now, u64::try_from(next.max(0)).unwrap_or(0)) && !dangling(db, &device)? {
            return Ok(true);
        }
    }
    Ok(false)
}

fn rest(db: &Connection, now: u64) -> Result<Duration> {
    let soonest: Option<i64> = db
        .query_row(
            "SELECT MIN(next_due_at) FROM workspace_schedules",
            [],
            |row| row.get(0),
        )
        .optional()?
        .flatten();
    Ok(soonest.map_or(Duration::MAX, |next| {
        Duration::from_secs((next - i64::try_from(now).unwrap_or(0)).max(0) as u64)
    }))
}

/// The controller's clock for schedules: a due and unstarted device fires once, a
/// dangling one stays visible as uncertain. After registration, only a due device writes.
pub fn tick(root: &Path) -> Result<Option<Duration>> {
    let path = root.join("journal.sqlite3");
    {
        let db = crate::storage::read_database(&path)?;
        let now: i64 = db.query_row("SELECT unixepoch('now')", [], |row| row.get(0))?;
        if db
            .prepare("SELECT 1 FROM workspace_schedules WHERE device=?1")?
            .exists([DEVICE])?
            && !due_any(&db, u64::try_from(now.max(0)).unwrap_or(0))?
        {
            return Ok(Some(rest(&db, u64::try_from(now.max(0)).unwrap_or(0))?));
        }
    }
    let mut db = crate::storage::database(&path)?;
    let tx = crate::journal::store::begin(&mut db)?;
    let at: i64 = tx.query_row("SELECT unixepoch('now')", [], |row| row.get(0))?;
    tx.execute(
        "INSERT OR IGNORE INTO workspace_schedules(device,interval_seconds,next_due_at) VALUES(?1,?2,?3+?2)",
        params![DEVICE, i64::try_from(generated::period())?, at],
    )?;
    run_due(&tx, root, u64::try_from(at.max(0)).unwrap_or(0))?;
    tx.commit()?;
    Ok(None)
}

/// Every registered device, uncertain ones first, for the company index.
pub fn project(db: &Connection) -> Result<Vec<ScheduleView>> {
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
    if let Some(view) = views.iter_mut().find(|v| v.device == DEVICE) {
        view.premortem = premortem::latest(db)?;
        if view.premortem.is_none() && view.last_result.is_some() {
            view.last_result = Some("No goal evidence".into());
        }
    }
    Ok(views)
}
