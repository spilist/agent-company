pub mod generated;
#[cfg(test)]
mod model_tests;

use super::{
    Result,
    types::{Condition, Level},
};
use generated::{Change, Seen};
use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;
use serde_json::{Value, json};
use std::path::Path;

/// One occurrence of a standing condition as the board shows it beside the condition.
#[derive(Debug, Serialize)]
pub struct Occurrence {
    pub id: i64,
    pub key: String,
    pub cause: String,
    pub began_at: String,
    pub waiting: bool,
    pub told: Option<String>,
}

/// How many occurrences began in the counted days and where each was told.
#[derive(Debug, Serialize)]
pub struct Count {
    pub days: u64,
    pub began: u64,
    pub told_owner: u64,
    pub told_main: u64,
    pub untold: u64,
    pub open: u64,
    pub kept_days: u64,
    pub kept_rows: u64,
}

const TOLD: &str = "FROM workspace_occurrences o LEFT JOIN workspace_comments c ON c.id='duty-occurrence-'||o.id AND c.actor=o.source LEFT JOIN workspace_threads t ON t.id=c.thread";

fn seen(level: Level) -> Seen {
    match level {
        Level::Ok => Seen::Ok,
        Level::Attention => Seen::Attention,
        Level::Unknown => Seen::Unknown,
    }
}

fn lasted(db: &Connection, condition: &Condition) -> Result<bool> {
    let reported = condition.reported == Level::Unknown;
    let (limit, age): (i64, Option<i64>) = db.query_row(
        "SELECT unknown_seconds,CAST((julianday('now')-julianday(CASE WHEN ?3 THEN since ELSE observed_at END))*86400 AS INTEGER)-CASE WHEN ?3 THEN 0 ELSE valid_seconds END FROM workspace_readings WHERE source=?1 AND subject=?2",
        params![condition.session, condition.subject, reported],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )?;
    Ok(generated::lasting(
        u64::try_from(age.unwrap_or(0).max(0))?,
        u64::try_from(limit)?,
    ))
}

fn changes(db: &Connection, source: Option<&str>) -> Result<Vec<(String, String, Change)>> {
    let open: Vec<(String, String)> = db
        .prepare("SELECT source,subject FROM workspace_occurrences WHERE ended_at IS NULL")?
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let mut sights = Vec::new();
    for condition in super::readings::all(db)? {
        let level = seen(condition.level);
        let long = level == Seen::Unknown && lasted(db, &condition)?;
        sights.push((condition.session, condition.subject, level, long));
    }
    for (session, subject) in &open {
        if !sights.iter().any(|s| s.0 == *session && s.1 == *subject) {
            sights.push((session.clone(), subject.clone(), Seen::Absent, false));
        }
    }
    Ok(sights
        .into_iter()
        .filter(|sight| source.is_none_or(|id| sight.0 == id))
        .filter_map(|(session, subject, level, long)| {
            let active = open.iter().any(|o| o.0 == session && o.1 == subject);
            let change = generated::change(active, level, long);
            (change != Change::None).then_some((session, subject, change))
        })
        .collect())
}

/// Begins and ends occurrences for what the readings say now, and bounds the record.
pub fn settle(db: &Connection, at: &str, source: Option<&str>) -> Result<usize> {
    let changes = changes(db, source)?;
    for (session, subject, change) in &changes {
        match change {
            Change::Begin(cause) => {
                db.execute(
                    "INSERT INTO workspace_occurrences(source,subject,cause,began_at) VALUES (?1,?2,?3,?4)",
                    params![session, subject, cause.name(), at],
                )?;
                db.execute(
                    "DELETE FROM workspace_occurrences WHERE ended_at IS NOT NULL AND (julianday('now')-julianday(began_at)>?1 OR id NOT IN (SELECT id FROM workspace_occurrences ORDER BY id DESC LIMIT ?2))",
                    params![i64::try_from(generated::KEPT_DAYS)?, i64::try_from(generated::KEPT_ROWS)?],
                )?;
            }
            Change::Finish => {
                db.execute(
                    "UPDATE workspace_occurrences SET ended_at=?3 WHERE source=?1 AND subject=?2 AND ended_at IS NULL",
                    params![session, subject, at],
                )?;
            }
            Change::None => (),
        }
    }
    Ok(changes.len())
}

/// The controller's own clock: a reporter that went quiet reports nothing, so unknown that has
/// lasted is found here. Nothing is written unless something is due.
pub fn tick(root: &Path) -> Result<()> {
    let path = root.join("journal.sqlite3");
    if changes(&crate::storage::read_database(&path)?, None)?.is_empty() {
        return Ok(());
    }
    let mut db = crate::storage::database(&path)?;
    let tx = crate::journal::store::begin(&mut db)?;
    let at: String = tx.query_row("SELECT strftime('%Y-%m-%dT%H:%M:%fZ','now')", [], |row| {
        row.get(0)
    })?;
    settle(&tx, &at, None)?;
    Ok(tx.commit()?)
}

/// What a reporter needs after a report: its open occurrences, and while one is untold, which
/// sessions exist, which is main, main's earliest conversation and each session's own earliest one.
pub fn reported(db: &Connection, source: &str) -> Result<Value> {
    let open: Vec<Value> = db
        .prepare(&format!("SELECT o.id,o.subject,o.cause,o.began_at,c.thread IS NOT NULL {TOLD} WHERE o.source=?1 AND o.ended_at IS NULL ORDER BY o.id"))?
        .query_map([source], |row| {
            let id: i64 = row.get(0)?;
            Ok(json!({"id":id,"key":format!("duty-occurrence-{id}"),"subject":row.get::<_, String>(1)?,"cause":row.get::<_, String>(2)?,"began_at":row.get::<_, String>(3)?,"told":row.get::<_, bool>(4)?}))
        })?
        .collect::<rusqlite::Result<_>>()?;
    if open.iter().all(|o| o["told"] == true) {
        return Ok(json!({"open":open}));
    }
    let sessions: Vec<String> = db
        .prepare("SELECT id FROM workspace_sessions ORDER BY id")?
        .query_map([], |row| row.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    let mut conversations = serde_json::Map::new();
    for (session, thread) in db
        .prepare("SELECT session,id FROM workspace_threads WHERE session IS NOT NULL AND target_key='session:'||session ORDER BY rowid DESC")?
        .query_map([], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)))?
        .collect::<rusqlite::Result<Vec<_>>>()?
    {
        conversations.insert(session, json!(thread));
    }
    let main: Option<String> = db
        .query_row(
            "SELECT id FROM workspace_threads WHERE target_key='main' AND route_role='main' AND session IS NOT NULL ORDER BY rowid LIMIT 1",
            [],
            |row| row.get(0),
        )
        .optional()?;
    Ok(
        json!({"open":open,"sessions":sessions,"main":super::lifecycle::main_session(db)?,"main_conversation":main,"conversations":conversations}),
    )
}

/// Puts each condition's open occurrence beside it.
pub fn attach(db: &Connection, conditions: &mut [Condition]) -> Result<()> {
    for condition in conditions {
        condition.occurrence = db
            .query_row(
                &format!("SELECT o.id,o.cause,o.began_at,c.thread,COALESCE(t.target_key<>'main',0) {TOLD} WHERE o.source=?1 AND o.subject=?2 AND o.ended_at IS NULL"),
                params![condition.session, condition.subject],
                |row| {
                    let id: i64 = row.get(0)?;
                    Ok(Occurrence {
                        id,
                        key: format!("duty-occurrence-{id}"),
                        cause: row.get(1)?,
                        began_at: row.get(2)?,
                        waiting: generated::waiting(true, row.get(4)?),
                        told: row.get(3)?,
                    })
                },
            )
            .optional()?;
    }
    Ok(())
}

pub fn count(db: &Connection) -> Result<Count> {
    let (began, owner, main, open): (i64, i64, i64, i64) = db.query_row(
        &format!("SELECT COUNT(*),COALESCE(SUM(c.id IS NOT NULL AND t.target_key<>'main'),0),COALESCE(SUM(c.id IS NOT NULL AND t.target_key='main'),0),COALESCE(SUM(o.ended_at IS NULL),0) {TOLD} WHERE julianday('now')-julianday(o.began_at)<=?1"),
        [i64::try_from(generated::COUNT_DAYS)?],
        |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
    )?;
    Ok(Count {
        days: generated::COUNT_DAYS,
        began: u64::try_from(began)?,
        told_owner: u64::try_from(owner)?,
        told_main: u64::try_from(main)?,
        untold: u64::try_from(began - owner - main)?,
        open: u64::try_from(open)?,
        kept_days: generated::KEPT_DAYS,
        kept_rows: generated::KEPT_ROWS,
    })
}
