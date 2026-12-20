use super::super::Result;
use super::record::{RunRecord, Tokens};
use crate::storage;
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use std::path::Path;

const FILE: &str = "worker-reviewers.sqlite";
const DAY_MS: u64 = 86_400_000;
const KEEP: u64 = 100;

pub(super) struct Stored {
    pub record: RunRecord,
    pub result: Option<String>,
    pub parts: u64,
    pub posted: u64,
    pub deadline: u64,
    pub updated_at: u64,
    pub integrity_failed: bool,
}

fn now() -> u64 {
    std::time::UNIX_EPOCH
        .elapsed()
        .unwrap_or_default()
        .as_millis() as u64
}

fn database(root: &Path) -> Result<Connection> {
    let db = storage::database(&root.join(FILE))?;
    db.execute_batch(
        "PRAGMA max_page_count = 16384;
CREATE TABLE IF NOT EXISTS runs(
 id TEXT PRIMARY KEY, at INTEGER NOT NULL, deadline INTEGER NOT NULL, thread TEXT NOT NULL,
 subject TEXT, agent TEXT, profile TEXT, provider TEXT, account TEXT, model TEXT, session TEXT,
 path TEXT, commit_sha TEXT, prompt_sha TEXT, critique_sha TEXT,
 duration_ms INTEGER, exit_code INTEGER, status TEXT NOT NULL, reason TEXT,
 tokens_input INTEGER, tokens_read INTEGER, tokens_write INTEGER, tokens_output INTEGER,
 result TEXT, result_sha256 TEXT, result_bytes INTEGER, parts INTEGER,
 posted INTEGER NOT NULL DEFAULT 0, comment TEXT, posted_by TEXT, updated_at INTEGER NOT NULL
) STRICT;",
    )?;
    Ok(db)
}

const UPSERT: &str = "INSERT INTO runs(id,at,deadline,thread,subject,agent,profile,provider,account,model,session,path,commit_sha,prompt_sha,critique_sha,duration_ms,exit_code,status,reason,tokens_input,tokens_read,tokens_write,tokens_output,result,result_sha256,result_bytes,parts,posted,comment,posted_by,updated_at)
 VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19,?20,?21,?22,?23,?24,?25,?26,?27,?28,?29,?30,?31)
 ON CONFLICT(id) DO UPDATE SET deadline=excluded.deadline,subject=excluded.subject,agent=excluded.agent,profile=excluded.profile,provider=excluded.provider,account=excluded.account,model=excluded.model,session=excluded.session,path=excluded.path,commit_sha=excluded.commit_sha,prompt_sha=excluded.prompt_sha,critique_sha=excluded.critique_sha,duration_ms=excluded.duration_ms,exit_code=excluded.exit_code,status=excluded.status,reason=excluded.reason,tokens_input=excluded.tokens_input,tokens_read=excluded.tokens_read,tokens_write=excluded.tokens_write,tokens_output=excluded.tokens_output,result=excluded.result,result_sha256=excluded.result_sha256,result_bytes=excluded.result_bytes,parts=excluded.parts,posted=excluded.posted,comment=excluded.comment,posted_by=excluded.posted_by,updated_at=excluded.updated_at";

fn write(
    db: &Connection,
    record: &RunRecord,
    result: Option<&str>,
    parts: u64,
    posted: u64,
    deadline: u64,
) -> Result<()> {
    let int = |v: Option<u64>| v.and_then(|n| i64::try_from(n).ok());
    db.execute(
        UPSERT,
        params![
            record.id,
            record.at as i64,
            deadline as i64,
            record.thread,
            record.subject,
            record.agent,
            record.profile,
            record.provider,
            record.account,
            record.model,
            record.session,
            record.path,
            record.commit,
            record.prompt_sha256,
            record.critique_skill_sha256,
            int(record.duration_ms),
            record.exit.map(i64::from),
            record.status,
            record.reason,
            int(record.tokens.input),
            int(record.tokens.read),
            int(record.tokens.write),
            int(record.tokens.output),
            result,
            record.result_sha256,
            int(record.result_bytes),
            parts as i64,
            posted as i64,
            record.comment,
            record.posted_by,
            now() as i64,
        ],
    )?;
    Ok(())
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Destination {
    Same,
    Different,
    Legacy,
}

pub(super) fn insert_started(
    root: &Path,
    record: &RunRecord,
    deadline: u64,
    endpoint: &str,
) -> Result<Option<(Stored, Destination)>> {
    let mut db = database(root)?;
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    tx.execute_batch(
        "CREATE TABLE IF NOT EXISTS run_destinations(
        id TEXT PRIMARY KEY REFERENCES runs(id) ON DELETE CASCADE,
        endpoint_sha256 TEXT NOT NULL
    ) STRICT;",
    )?;
    let destination = storage::digest(endpoint.trim_end_matches('/').as_bytes());
    let claimed = tx.execute(
        "INSERT OR IGNORE INTO runs(id,at,deadline,thread,path,status,posted,updated_at) VALUES (?1,?2,?3,?4,?5,?6,0,?7)",
        params![
            record.id,
            record.at as i64,
            deadline as i64,
            record.thread,
            record.path,
            record.status,
            now() as i64,
        ],
    )?;
    if claimed == 1 {
        tx.execute(
            "INSERT INTO run_destinations(id,endpoint_sha256) VALUES (?1,?2)",
            params![record.id, destination],
        )?;
        tx.commit()?;
        return Ok(None);
    }
    let previous: Option<String> = tx
        .query_row(
            "SELECT endpoint_sha256 FROM run_destinations WHERE id=?1",
            [&record.id],
            |row| row.get(0),
        )
        .optional()?;
    let stored = load(&tx, &record.id)?.ok_or("같은 --id 기록을 읽을 수 없음")?;
    tx.rollback()?;
    let destination = match previous {
        None => Destination::Legacy,
        Some(original) if original == destination => Destination::Same,
        Some(_) => Destination::Different,
    };
    Ok(Some((stored, destination)))
}

pub(super) fn save(
    root: &Path,
    record: &RunRecord,
    result: Option<&str>,
    parts: u64,
    posted: u64,
    deadline: u64,
) -> Result<()> {
    write(&database(root)?, record, result, parts, posted, deadline)
}

fn read_record(row: &rusqlite::Row<'_>) -> rusqlite::Result<RunRecord> {
    let t = |i: usize| {
        row.get::<_, Option<i64>>(i)
            .map(|v| v.and_then(|n| u64::try_from(n).ok()))
    };
    Ok(RunRecord {
        id: row.get(0)?,
        at: row.get::<_, i64>(1)? as u64,
        thread: row.get(3)?,
        subject: row.get(4)?,
        agent: row.get(5)?,
        profile: row.get(6)?,
        provider: row.get(7)?,
        account: row.get(8)?,
        model: row.get(9)?,
        session: row.get(10)?,
        path: row.get(11)?,
        commit: row.get(12)?,
        prompt_sha256: row.get(13)?,
        critique_skill_sha256: row.get(14)?,
        duration_ms: t(15)?,
        exit: row
            .get::<_, Option<i64>>(16)?
            .and_then(|n| i32::try_from(n).ok()),
        status: row.get(17)?,
        verified: row.get::<_, Option<String>>(18)?.as_deref()
            != Some(super::record::INTEGRITY_REASON),
        reason: row.get(18)?,
        tokens: Tokens {
            input: t(19)?,
            read: t(20)?,
            write: t(21)?,
            output: t(22)?,
        },
        result_sha256: row.get(24)?,
        result_bytes: t(25)?,
        result_parts: t(26)?,
        comment: row.get(28)?,
        posted_by: row.get(29)?,
    })
}

fn result_intact(record: &RunRecord, result: Option<&str>) -> bool {
    match (result, record.result_sha256.as_deref()) {
        (None, None) => record.status != "succeeded",
        (Some(text), Some(sha)) => storage::digest(text.as_bytes()) == sha,
        _ => false,
    }
}

fn mark_integrity_failed(record: &mut RunRecord) {
    record.status = "failed".into();
    record.reason = Some(super::record::INTEGRITY_REASON.into());
    record.comment = None;
    record.verified = false;
    record.result_sha256 = None;
    record.result_bytes = None;
    record.result_parts = None;
}

const SELECT: &str = "SELECT id,at,deadline,thread,subject,agent,profile,provider,account,model,session,path,commit_sha,prompt_sha,critique_sha,duration_ms,exit_code,status,reason,tokens_input,tokens_read,tokens_write,tokens_output,result,result_sha256,result_bytes,parts,posted,comment,posted_by,updated_at,deadline FROM runs";

pub(super) fn get(root: &Path, id: &str) -> Result<Option<Stored>> {
    if !root.join(FILE).exists() {
        return Ok(None);
    }
    let Ok(db) = storage::read_database(&root.join(FILE)) else {
        return Ok(None);
    };
    load(&db, id)
}

fn load(db: &Connection, id: &str) -> Result<Option<Stored>> {
    let Ok(mut stmt) = db.prepare(&format!("{SELECT} WHERE id=?1")) else {
        return Ok(None);
    };
    let mut rows = stmt.query([id])?;
    let Some(row) = rows.next()? else {
        return Ok(None);
    };
    let mut record = read_record(row)?;
    let mut result = row.get::<_, Option<String>>(23)?;
    let parts = row
        .get::<_, Option<i64>>(26)?
        .and_then(|n| u64::try_from(n).ok())
        .unwrap_or(0);
    let posted = row.get::<_, i64>(27)? as u64;
    let deadline = row.get::<_, i64>(2)? as u64;
    let updated_at = row.get::<_, i64>(30)? as u64;
    drop(rows);
    drop(stmt);
    let integrity_failed = !result_intact(&record, result.as_deref());
    if integrity_failed {
        mark_integrity_failed(&mut record);
        result = None;
    } else if now() > deadline {
        if record.status == "started" {
            record.status = "failed".into();
            record.reason = Some("결과 기록 전 중단됨".into());
        } else if record.status == "posting" {
            record.status = "failed".into();
            record.reason = Some("게시 완료 기록 전 중단됨".into());
        }
    }
    Ok(Some(Stored {
        record,
        result,
        parts,
        posted,
        deadline,
        updated_at,
        integrity_failed,
    }))
}

pub(super) fn claim_resume(root: &Path, stored: &Stored, deadline: u64) -> Result<bool> {
    let db = database(root)?;
    let updated = now().max(stored.updated_at.saturating_add(1));
    let changed = db.execute(
        "UPDATE runs SET status='posting', deadline=?1, updated_at=?2 WHERE id=?3 AND updated_at=?4 AND posted=?5 AND status IN ('failed','posting','started')",
        params![
            deadline as i64,
            updated as i64,
            stored.record.id,
            stored.updated_at as i64,
            stored.posted as i64,
        ],
    )?;
    Ok(changed == 1)
}

pub(super) fn reconcile_stale(root: &Path, at: u64) -> Result<()> {
    if !root.join(FILE).exists() {
        return Ok(());
    }
    let Ok(db) = database(root) else {
        return Ok(());
    };
    db.execute(
        "UPDATE runs SET status='failed', reason=CASE WHEN status='posting' THEN COALESCE(reason,'게시 완료 기록 전 중단되어 실패') ELSE COALESCE(reason,'결과 기록 전 중단되어 실패') END, updated_at=?1 WHERE status IN ('started','posting') AND deadline < ?2",
        params![at as i64, at as i64],
    )?;
    Ok(())
}

pub(super) fn prune(root: &Path, at: u64) -> Result<()> {
    let db = database(root)?;
    let cutoff = at.saturating_sub(30 * DAY_MS) as i64;
    db.execute(
        "DELETE FROM runs WHERE status!='started' AND (at < ?1 OR id NOT IN (SELECT id FROM runs WHERE status!='started' ORDER BY at DESC LIMIT ?2))",
        params![cutoff, KEEP as i64],
    )?;
    Ok(())
}

pub(super) fn list(root: &Path) -> Vec<RunRecord> {
    if !root.join(FILE).exists() {
        return vec![];
    }
    let Ok(db) = storage::read_database(&root.join(FILE)) else {
        return vec![];
    };
    let Ok(mut stmt) = db.prepare(&format!("{SELECT} ORDER BY at DESC LIMIT 300")) else {
        return vec![];
    };
    let Ok(rows) = stmt.query_map([], |row| {
        let mut record = read_record(row)?;
        let result = row.get::<_, Option<String>>(23)?;
        if !result_intact(&record, result.as_deref()) {
            mark_integrity_failed(&mut record);
        }
        let deadline = row.get::<_, i64>(31)? as u64;
        Ok((deadline, record))
    }) else {
        return vec![];
    };
    let now = now();
    rows.filter_map(|row| row.ok())
        .map(|(deadline, mut record)| {
            if now > deadline {
                if record.status == "started" {
                    record.status = "failed".into();
                    record.reason = Some("결과 기록 전 중단된 실행".into());
                } else if record.status == "posting" {
                    record.status = "failed".into();
                    record.reason = Some("게시 완료 기록 전 중단된 실행".into());
                }
            }
            record
        })
        .collect()
}

pub(super) fn tag(root: &Path) -> String {
    if !root.join(FILE).exists() {
        return String::new();
    }
    let Ok(db) = storage::read_database(&root.join(FILE)) else {
        return String::new();
    };
    let Ok(mut stmt) = db.prepare("SELECT id,status,updated_at FROM runs ORDER BY id") else {
        return String::new();
    };
    let rows: std::result::Result<Vec<String>, rusqlite::Error> = stmt
        .query_map([], |r| {
            Ok(format!(
                "{}:{}:{}",
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, i64>(2)?
            ))
        })
        .and_then(|it| it.collect());
    rows.map(|rows| storage::digest(rows.join("|").as_bytes()))
        .unwrap_or_default()
}
