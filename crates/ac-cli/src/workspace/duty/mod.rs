pub mod generated;
#[test]
fn every_translated_rule_matches_its_lean_definition_on_every_sample() {
    crate::test_lean::compare("workspace/duty", &[("duty", generated::rule)]);
}

use super::{
    Result,
    types::{Command, Condition, Level, Request},
};
use generated::{Change, Placement, Seen, Telling};
use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;
use serde_json::{Value, json};
use std::{path::Path, time::Duration};

/// The open occurrence beside a condition: its own, or its silent reporter's outage.
#[derive(Debug, Serialize)]
pub struct Occurrence {
    pub id: i64,
    pub key: String,
    pub kind: String,
    pub cause: String,
    pub began_at: String,
    /// `owner`, `main` or `waiting`.
    pub placement: &'static str,
    /// The words the board shows.
    pub state: String,
    pub told: Option<String>,
}

/// Occurrences that began in the counted days and where each was told; a reporter's outage is
/// counted apart from its conditions.
#[derive(Debug, Default, Serialize)]
pub struct Count {
    pub days: u64,
    pub began: u64,
    pub told_owner: u64,
    pub told_main: u64,
    pub untold: u64,
    pub open: u64,
    pub outages: u64,
    pub outages_told: u64,
    pub kept_days: u64,
    pub kept_rows: u64,
}

pub(super) const TOLD: &str = "FROM workspace_occurrences o LEFT JOIN workspace_comments c ON c.id=o.key AND c.actor=CASE o.kind WHEN 'outage' THEN 'controller' ELSE o.source END LEFT JOIN workspace_threads t ON t.id=c.thread";

struct Sight {
    outage: bool,
    source: String,
    subject: String,
    change: Change,
    began_at: Option<String>,
}

fn seconds(value: Option<i64>) -> u64 {
    u64::try_from(value.unwrap_or(0).max(0)).unwrap_or(0)
}

fn changes(db: &Connection, source: Option<&str>) -> Result<Vec<Sight>> {
    let open: Vec<(bool, String, String)> = db
        .prepare(
            "SELECT kind='outage',source,subject FROM workspace_occurrences WHERE ended_at IS NULL",
        )?
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let active = |outage: bool, id: &str, subject: &str| {
        open.iter()
            .any(|o| *o == (outage, id.into(), subject.into()))
    };
    let conditions = super::readings::all(db)?;
    let mut sights = Vec::new();
    for condition in &conditions {
        let (unknown, settle, age, reported): (i64, i64, Option<i64>, Option<i64>) = db.query_row(
            "SELECT unknown_seconds,settle_seconds,CAST((julianday('now')-julianday(since))*86400 AS INTEGER),CAST((julianday('now')-julianday(MAX(since,COALESCE(resumed_at,since))))*86400 AS INTEGER) FROM workspace_readings WHERE source=?1 AND subject=?2",
            params![condition.session, condition.subject],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        )?;
        let seen = match (condition.stale, condition.level) {
            (true, _) => Seen::Silent,
            (false, Level::Ok) => Seen::Ok,
            (false, Level::Attention) => Seen::Attention,
            (false, Level::Unknown) => Seen::Unknown,
        };
        sights.push(Sight {
            outage: false,
            source: condition.session.clone(),
            subject: condition.subject.clone(),
            change: generated::change(
                active(false, &condition.session, &condition.subject),
                seen,
                generated::lasting(seconds(reported), seconds(Some(unknown))),
                age.is_some() && generated::settling(seconds(age), seconds(Some(settle))),
            ),
            began_at: (seen == Seen::Attention).then(|| condition.since.clone()),
        });
    }
    let mut reporters: Vec<&str> = conditions.iter().map(|c| c.session.as_str()).collect();
    reporters.dedup();
    for reporter in reporters {
        let (last, quiet, limit, back, settle): (String, Option<i64>, i64, Option<i64>, i64) = db.query_row(
            "SELECT MAX(observed_at),CAST((julianday('now')-julianday(MAX(observed_at)))*86400 AS INTEGER)-MAX(valid_seconds),MAX(unknown_seconds),CAST((julianday('now')-julianday(MAX(COALESCE(resumed_at,since))))*86400 AS INTEGER),MAX(settle_seconds) FROM workspace_readings WHERE source=?1",
            [reporter],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?)),
        )?;
        let silent = conditions.iter().any(|c| c.session == reporter && c.stale);
        sights.push(Sight {
            outage: true,
            source: reporter.into(),
            subject: String::new(),
            change: generated::outage(
                active(true, reporter, ""),
                silent,
                generated::lasting(seconds(quiet), seconds(Some(limit))),
                back.is_some() && generated::settling(seconds(back), seconds(Some(settle))),
            ),
            began_at: Some(last),
        });
    }
    for (outage, id, subject) in &open {
        let reported = conditions
            .iter()
            .any(|c| c.session == *id && (*outage || c.subject == *subject));
        if !reported {
            sights.push(Sight {
                outage: *outage,
                source: id.clone(),
                subject: subject.clone(),
                change: if *outage {
                    generated::outage(true, false, false, true)
                } else {
                    generated::change(true, Seen::Absent, false, false)
                },
                began_at: None,
            });
        }
    }
    sights
        .retain(|sight| sight.change != Change::None && source.is_none_or(|id| sight.source == id));
    Ok(sights)
}

fn prune(db: &Connection) -> Result<()> {
    let rows: Vec<(i64, bool, Option<i64>)> = db
        .prepare("SELECT id,ended_at IS NOT NULL,CAST(julianday('now')-julianday(began_at) AS INTEGER) FROM workspace_occurrences ORDER BY id DESC")?
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?
        .collect::<rusqlite::Result<_>>()?;
    for (rank, (id, ended, age)) in (0u64..).zip(rows) {
        if ended && !generated::kept(seconds(age), rank) {
            db.execute("DELETE FROM workspace_occurrences WHERE id=?1", [id])?;
        }
    }
    Ok(())
}

fn operational_conversation(db: &Connection) -> Result<Option<String>> {
    Ok(db
        .query_row(
            "SELECT t.id FROM workspace_threads t WHERE t.target_key='main' AND t.route_role='main' AND t.session IS NOT NULL
             AND NOT EXISTS (SELECT 1 FROM workspace_questions q WHERE q.thread=t.id AND json_extract(q.document,'$.actor')='controller')
             AND COALESCE((SELECT c.actor FROM workspace_comments c
                           WHERE c.thread=t.id AND c.actor<>'controller'
                             AND COALESCE(json_extract(c.source,'$.kind'),'message') NOT IN ('report_notice','wait_notice','landing_review')
                           ORDER BY c.sequence LIMIT 1),'') <> 'commander'
             ORDER BY t.rowid DESC LIMIT 1",
            [],
            |row| row.get(0),
        )
        .optional()?)
}

pub fn main_conversation(db: &Connection) -> Result<Option<String>> {
    operational_conversation(db)
}

pub fn ensure_main_conversation(db: &Connection) -> Result<Option<String>> {
    if let Some(thread) = operational_conversation(db)? {
        return Ok(Some(thread));
    }
    let Some(main) = super::lifecycle::main_session(db)? else {
        return Ok(None);
    };
    for suffix in 1..=16 {
        let id = if suffix == 1 {
            "main-operations-thread".to_owned()
        } else {
            format!("main-operations-thread-{suffix}")
        };
        let exists: bool = db.query_row(
            "SELECT EXISTS(SELECT 1 FROM workspace_threads WHERE id=?1)",
            [&id],
            |row| row.get(0),
        )?;
        if !exists {
            db.execute(
                "INSERT INTO workspace_threads(id,target_key,target,revision,generation,session,route_role) VALUES (?1,'main','{\"kind\":\"main\"}',1,1,?2,'main')",
                params![id, main],
            )?;
            return Ok(Some(id));
        }
    }
    Err("No free operational main conversation id".into())
}

/// Open outages that main has not been told of: number, reporter and its last report. One whose
/// key another author already holds is left untold and is never written.
fn unannounced(db: &Connection) -> Result<Vec<(i64, String, String)>> {
    Ok(db
        .prepare(&format!("SELECT o.id,o.source,o.began_at,c.id IS NOT NULL {TOLD} WHERE o.kind='outage' AND o.ended_at IS NULL AND NOT EXISTS(SELECT 1 FROM workspace_comments held WHERE held.id=o.key AND held.actor<>'controller')"))?
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get::<_, bool>(3)?)))?
        .collect::<rusqlite::Result<Vec<_>>>()?
        .into_iter()
        .filter(|(_, _, _, told)| generated::tell_outage(true, *told) == Telling::Main)
        .map(|(id, reporter, last, _)| (id, reporter, last))
        .collect())
}

/// The controller's one post per outage, under its own name, into main's conversation.
fn announce(db: &Connection, at: &str) -> Result<()> {
    let Some(thread) = ensure_main_conversation(db)? else {
        return Ok(());
    };
    for (id, reporter, last) in unannounced(db)? {
        let unknown: i64 = db.query_row(
            "SELECT COUNT(*) FROM workspace_readings WHERE source=?1",
            [&reporter],
            |row| row.get(0),
        )?;
        let body = format!(
            "Reporter {reporter} has gone quiet: its last report arrived {last}, and its {unknown} standing condition(s) are unknown until it reports again.\nThe workspace controller posts this once per outage. It is an observation, not an instruction; the board shows the conditions."
        );
        let request = Request {
            key: generated::duty_key(u64::try_from(id)?, "controller"),
            actor: "controller".into(),
            acting: None,
            command: Command::Comment {
                opinion_only: None,
                landing_review: None,
                thread: thread.clone(),
                body: body.clone(),
                images: None,
                image_releases: None,
                in_reply_to: None,
                request_reply: None,
                reply_digest: None,
                outcome: None,
                reason: None,
                report: None,
            },
        };
        super::operations::append_comment(db, &request, &thread, &body, at)?;
    }
    Ok(())
}

/// Begins and ends occurrences for what the readings say now, bounds the record and tells main
/// of an outage.
pub fn settle(db: &Connection, at: &str, source: Option<&str>) -> Result<()> {
    for sight in changes(db, source)? {
        let kind = if sight.outage { "outage" } else { "condition" };
        match sight.change {
            Change::Begin(cause) => {
                db.execute(
                    "INSERT INTO workspace_occurrences(kind,source,subject,cause,began_at) VALUES (?1,?2,?3,?4,?5)",
                    params![kind, sight.source, sight.subject, generated::cause_stored(cause), sight.began_at.as_deref().unwrap_or(at)],
                )?;
                let id = db.last_insert_rowid();
                let author = if sight.outage {
                    "controller"
                } else {
                    &sight.source
                };
                db.execute(
                    "UPDATE workspace_occurrences SET key=?2 WHERE id=?1",
                    params![id, generated::duty_key(u64::try_from(id)?, author)],
                )?;
                prune(db)?;
            }
            Change::Finish => {
                db.execute(
                    "UPDATE workspace_occurrences SET ended_at=?4 WHERE kind=?1 AND source=?2 AND subject=?3 AND ended_at IS NULL",
                    params![kind, sight.source, sight.subject, at],
                )?;
            }
            Change::None => (),
        }
    }
    announce(db, at)
}

/// The controller's own clock: a reporter that went quiet reports nothing, so its outage, a
/// condition left unknown and fine that has settled are found here. Nothing is written unless
/// something is due.
pub fn tick(root: &Path) -> Result<Option<Duration>> {
    let path = root.join("journal.sqlite3");
    {
        let db = crate::storage::read_database(&path)?;
        let owed = super::lifecycle::main_session(&db)?.is_some() && !unannounced(&db)?.is_empty();
        if !owed && changes(&db, None)?.is_empty() {
            return Ok(Some(rest(&db)?));
        }
    }
    let mut db = crate::storage::database(&path)?;
    let tx = crate::journal::store::begin(&mut db)?;
    let at: String = tx.query_row("SELECT strftime('%Y-%m-%dT%H:%M:%fZ','now')", [], |row| {
        row.get(0)
    })?;
    settle(&tx, &at, None)?;
    tx.commit()?;
    Ok(None)
}

fn rest(db: &Connection) -> Result<Duration> {
    let seconds: Option<i64> = db.query_row(
        "WITH r AS (SELECT source,valid_seconds v,unknown_seconds u,settle_seconds s,unixepoch('now')-unixepoch(observed_at) seen,unixepoch('now')-unixepoch(since) age,unixepoch('now')-unixepoch(COALESCE(resumed_at,since)) back FROM workspace_readings),
        e(age,cap) AS (SELECT seen,v FROM r UNION ALL SELECT age,s FROM r UNION ALL SELECT MIN(age,back),u FROM r UNION ALL SELECT MIN(seen),MAX(v)+MAX(u) FROM r GROUP BY source UNION ALL SELECT MIN(back),MAX(s) FROM r GROUP BY source)
        SELECT MIN(CASE WHEN age<0 THEN 0 ELSE MAX(cap-age-2,0) END) FROM e WHERE age<=cap+2",
        [],
        |row| row.get(0),
    )?;
    Ok(seconds.map_or(Duration::MAX, |seconds| {
        Duration::from_secs(seconds.unsigned_abs())
    }))
}

/// What a reporter needs after a report: its conditions' open occurrences, and while one is
/// untold, which sessions exist, which is main, main's conversation and each session's own
/// earliest one.
pub fn reported(db: &Connection, source: &str) -> Result<Value> {
    let open: Vec<Value> = db
        .prepare(&format!("SELECT o.id,o.subject,o.cause,o.began_at,c.id IS NOT NULL,o.key,instr(COALESCE(c.body,''),'No local listener. Check the service address and startup log, then retry the read.') > 0,COALESCE((SELECT json_group_array(f.id) FROM workspace_comments f WHERE f.id GLOB 'watch-followup-'||o.id||'-*' AND f.actor=o.source),'[]') {TOLD} WHERE o.kind='condition' AND o.source=?1 AND o.ended_at IS NULL ORDER BY o.id"))?
        .query_map([source], |row| {
            Ok(json!({"id":row.get::<_, i64>(0)?,"key":row.get::<_, String>(5)?,"subject":row.get::<_, String>(1)?,"cause":row.get::<_, String>(2)?,"began_at":row.get::<_, String>(3)?,"told":row.get::<_, bool>(4)?,"no_listener_told":row.get::<_, bool>(6)?,"followups":serde_json::from_str::<Value>(&row.get::<_, String>(7)?).unwrap_or_default()}))
        })?
        .collect::<rusqlite::Result<_>>()?;
    if open
        .iter()
        .all(|occurrence| occurrence["told"] == true && occurrence["no_listener_told"] != true)
    {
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
    Ok(
        json!({"open":open,"sessions":sessions,"main":super::lifecycle::main_session(db)?,"main_conversation":ensure_main_conversation(db)?,"conversations":conversations}),
    )
}

/// Puts beside each condition its open occurrence, or its silent reporter's open outage.
pub fn attach(db: &Connection, conditions: &mut [Condition]) -> Result<()> {
    for condition in conditions {
        let find = |kind: &str, subject: &str| -> Result<Option<Occurrence>> {
            Ok(db
                .query_row(
                    &format!("SELECT o.id,o.cause,o.began_at,c.thread,c.id IS NOT NULL,COALESCE(t.target_key='main',0),COALESCE((SELECT json_extract(s.document,'$.label') FROM workspace_sessions s WHERE s.id=t.session),t.session,''),o.key {TOLD} WHERE o.kind=?1 AND o.source=?2 AND o.subject=?3 AND o.ended_at IS NULL"),
                    params![kind, condition.session, subject],
                    |row| {
                        let placement = generated::placed(row.get(4)?, row.get(5)?);
                        let label = generated::label(kind == "outage", placement);
                        let (placement, state) = match placement {
                            Placement::Owner => ("owner", format!("{label} {}", row.get::<_, String>(6)?)),
                            Placement::Main => ("main", label),
                            Placement::Waiting => ("waiting", label),
                        };
                        Ok(Occurrence {
                            id: row.get(0)?,
                            key: row.get(7)?,
                            kind: kind.into(),
                            cause: row.get(1)?,
                            began_at: row.get(2)?,
                            placement,
                            state,
                            told: row.get(3)?,
                        })
                    },
                )
                .optional()?)
        };
        condition.occurrence = match find("condition", &condition.subject)? {
            None if condition.stale => find("outage", "")?,
            found => found,
        };
    }
    Ok(())
}

pub fn count(db: &Connection) -> Result<Count> {
    let mut count = Count {
        days: generated::count_days(),
        kept_days: generated::kept_days(),
        kept_rows: generated::kept_rows(),
        ..Count::default()
    };
    let mut stmt = db.prepare(&format!("SELECT o.kind='outage',c.id IS NOT NULL,COALESCE(t.target_key='main',0),o.ended_at IS NULL {TOLD} WHERE julianday('now')-julianday(o.began_at)<=?1"))?;
    let rows = stmt.query_map([i64::try_from(generated::count_days())?], |row| {
        Ok((
            row.get::<_, bool>(0)?,
            row.get::<_, bool>(1)?,
            row.get::<_, bool>(2)?,
            row.get::<_, bool>(3)?,
        ))
    })?;
    for row in rows {
        let (outage, told, to_main, open) = row?;
        if outage {
            count.outages += 1;
            count.outages_told += u64::from(told);
            continue;
        }
        count.began += 1;
        count.open += u64::from(open);
        match generated::placed(told, to_main) {
            Placement::Owner => count.told_owner += 1,
            Placement::Main => count.told_main += 1,
            Placement::Waiting => count.untold += 1,
        }
    }
    Ok(count)
}
