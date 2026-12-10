//! Durable terminal input observations after a delegated Open.
use super::{Result, source_delivery};
use crate::{journal, storage};
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Value, json};
use std::{path::Path, time::Duration};

const ARCHIVE: &str = "terminal-source.sqlite3";
const CAPACITY: i64 = 4096;
mod compact;
type Candidate = (String, String, String, String, String, String, String);
type ReadRow = (
    String,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
);

/// Fence linked tasks in the later receipt-registration transaction.
pub(crate) fn enqueue(db: &Connection, token: &str) -> Result<()> {
    let (actor, session, later, transcript, command): (String,String,String,String,String) = db.query_row(
        "SELECT actor,provider_session,tool_id,transcript,command_digest FROM workspace_tool_receipts WHERE token=?1", [token],
        |r| Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?)),
    )?;
    let targets = db.prepare("SELECT c.task,c.provider_session,COALESCE((SELECT tool_id FROM workspace_terminal_followup_heads h WHERE h.task=c.task AND h.provider_session=c.provider_session),c.tool_id),w.session FROM workspace_tool_claims c JOIN tasks t ON t.id=c.task JOIN workspace_threads w ON json_extract(w.target,'$.kind')='task' AND json_extract(w.target,'$.id')=c.task WHERE (c.provider_session!=?1 OR c.tool_id!=?2) AND json_extract(t.document,'$.state.phase') IN ('ready','running','waiting','reported') ORDER BY c.task")?
        .query_map(params![session,later], |r| Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?,r.get::<_,String>(2)?,r.get::<_,Option<String>>(3)?)))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let count: i64 = db.query_row(
        "SELECT count(*) FROM workspace_terminal_followups",
        [],
        |r| r.get(0),
    )?;
    compact::reclaim(db, count + i64::try_from(targets.len())? - CAPACITY)?;
    let count: i64 = db.query_row(
        "SELECT count(*) FROM workspace_terminal_followups",
        [],
        |r| r.get(0),
    )?;
    if count + i64::try_from(targets.len())? > CAPACITY {
        record_overflow(db)?;
        return Ok(());
    }
    for (task, original_session, prior, receiver) in targets {
        let id = storage::digest(serde_json::to_string(&(&task, token))?.as_bytes());
        db.execute("INSERT OR IGNORE INTO workspace_terminal_followups(id,task,invocation_token,source_actor,provider_session,prior_tool,later_tool,transcript,command_digest,state) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,'pending')",params![id,task,token,actor,session,prior,later,transcript,command])?;
        if original_session != session {
            unknown(
                db,
                &id,
                None,
                "Later input belongs to another provider session; its relationship to this work is unknown",
            )?;
        }
        if let Some(receiver) = receiver {
            db.execute("INSERT OR IGNORE INTO workspace_terminal_followup_receivers(followup,session) VALUES (?1,?2)",params![id,receiver])?;
        }
    }
    Ok(())
}

/// Preserve previous recipients and enroll a new task assignee.
pub(crate) fn enroll_route(db: &Connection, task: &str) -> Result<()> {
    db.execute("INSERT OR IGNORE INTO workspace_terminal_followup_receivers(followup,session) SELECT f.id,w.session FROM workspace_terminal_followups f JOIN workspace_threads w ON json_extract(w.target,'$.kind')='task' AND json_extract(w.target,'$.id')=f.task WHERE f.task=?1 AND f.state!='irrelevant' AND w.session IS NOT NULL",[task])?;
    Ok(())
}

pub(crate) fn enroll_thread(db: &Connection, thread: &str) -> Result<()> {
    let task: Option<String> = db.query_row("SELECT json_extract(target,'$.id') FROM workspace_threads WHERE id=?1 AND json_extract(target,'$.kind')='task'",[thread],|r|r.get(0)).optional()?;
    if let Some(task) = task {
        enroll_route(db, &task)?;
    }
    Ok(())
}

/// Checked atomically with the report.
pub(crate) fn report_clear(db: &Connection, root: &Path, task: &str, actor: &str) -> Result<bool> {
    let overflow: bool = db.query_row("SELECT EXISTS(SELECT 1 FROM workspace_tool_claims c JOIN workspace_terminal_followup_overflow o ON o.provider_session IN (c.provider_session,'*') WHERE c.task=?1 AND NOT EXISTS(SELECT 1 FROM workspace_terminal_followup_overflow_ack a WHERE a.task=c.task AND a.session=?2 AND a.provider_session=o.provider_session AND a.generation=o.generation))",params![task,actor],|r|r.get(0))?;
    let mut pending = overflow || compact::outstanding(db, task, actor)?;
    let mut unknown = false;
    let mut unread = false;
    let mut stmt = db.prepare("SELECT f.state, f.source_digest, r.acknowledged_digest, f.source, f.id FROM workspace_terminal_followups f JOIN workspace_terminal_followup_receivers r ON r.followup=f.id WHERE f.task=?1 AND r.session=?2")?;
    for row in stmt.query_map(params![task, actor], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, Option<String>>(1)?,
            r.get::<_, Option<String>>(2)?,
            r.get::<_, Option<String>>(3)?,
            r.get::<_, String>(4)?,
        ))
    })? {
        let (state, digest, ack, source, id) = row?;
        let held = digest.is_some() && digest == ack;
        pending |= state == "pending";
        unknown |= state == "unknown" && !held;
        unknown |= state == "unknown" && !verify_unknown(db, &id).unwrap_or(false);
        unknown |= state == "ready"
            && source
                .as_deref()
                .zip(digest.as_deref())
                .is_none_or(|(source, digest)| storage::digest(source.as_bytes()) != digest);
        unknown |= state == "ready" && !verify_source(db, root, &id).unwrap_or(false);
        unread |= state == "ready" && !held;
    }
    Ok(super::generated::followup_report_clear(
        pending, unknown, unread,
    ))
}

/// Progress one capture in the source worker, which serializes archive writes.
pub(crate) fn tick(root: &Path) -> Result<Option<Duration>> {
    let db = storage::read_database(&root.join("journal.sqlite3"))?;
    let candidate: Option<Candidate> = db.query_row("SELECT f.id,f.source_actor,f.provider_session,CASE WHEN f.prior_tool=f.later_tool THEN f.prior_tool ELSE COALESCE((SELECT h.tool_id FROM workspace_terminal_followup_heads h WHERE h.task=f.task AND h.provider_session=f.provider_session),f.prior_tool) END,f.later_tool,f.transcript,f.command_digest FROM workspace_terminal_followups f WHERE f.state='pending' AND (f.prior_tool!=f.later_tool OR EXISTS(SELECT 1 FROM workspace_tool_claims c WHERE c.task=f.task AND c.state IN ('ready','partial','unknown'))) ORDER BY f.rowid LIMIT 1",[],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?,r.get(5)?,r.get(6)?))).optional()?;
    drop(db);
    let Some((id, actor, session, prior, later, transcript, command)) = candidate else {
        return Ok(Some(Duration::from_secs(86400)));
    };
    if prior == later {
        let db = storage::read_database(&root.join("journal.sqlite3"))?;
        let (task,state): (String,String) = db.query_row("SELECT f.task,c.state FROM workspace_terminal_followups f JOIN workspace_tool_claims c ON c.task=f.task WHERE f.id=?1",[&id],|r|Ok((r.get(0)?,r.get(1)?)))?;
        drop(db);
        if state == "unknown" {
            let mut db = storage::database(&root.join("journal.sqlite3"))?;
            let tx = journal::store::begin(&mut db)?;
            initial_expired(&tx, &task)?;
            tx.commit()?;
        } else {
            initial_promoted(root, &task)?;
        }
        return Ok(Some(Duration::from_millis(10)));
    }
    let outcome = capture(
        root,
        &actor,
        &session,
        &prior,
        &later,
        &transcript,
        &command,
    );
    if matches!(outcome, Ok(None)) {
        return Ok(Some(Duration::from_millis(10)));
    }
    let mut db = storage::database(&root.join("journal.sqlite3"))?;
    let tx = journal::store::begin(&mut db)?;
    if matches!(&outcome, Ok(Some(_))) {
        tx.execute("INSERT INTO workspace_terminal_followup_heads(task,provider_session,tool_id) SELECT task,provider_session,later_tool FROM workspace_terminal_followups WHERE id=?1 AND state='pending' ON CONFLICT(task) DO UPDATE SET provider_session=excluded.provider_session,tool_id=excluded.tool_id",[&id])?;
    }
    match outcome {
        Ok(Some((head, Some(_event), _partial))) => {
            // An ancestral later input is not necessarily related to this task.
            // No task-specific scope has authorized sharing its contents.
            unknown(
                &tx,
                &id,
                Some(&head),
                "A later input was observed, but its task relevance and sharing authorization are unknown",
            )?;
        }
        Ok(Some((_, None, false))) => {
            tx.execute(
                "DELETE FROM workspace_terminal_followup_receivers WHERE followup=?1",
                [&id],
            )?;
            tx.execute(
                "DELETE FROM workspace_terminal_followups WHERE id=?1 AND state='pending'",
                [&id],
            )?;
        }
        Ok(Some((head, None, true))) => {
            unknown(
                &tx,
                &id,
                Some(&head),
                "The later input's origin, task relevance or sharing scope is unknown",
            )?;
        }
        Err(_) => {
            let active: bool = tx.query_row("SELECT EXISTS(SELECT 1 FROM workspace_terminal_followups f JOIN workspace_tool_receipts r ON r.token=f.invocation_token WHERE f.id=?1 AND r.closed=0 AND r.expires_at>=unixepoch('now'))",[&id],|r|r.get(0))?;
            if active {
                tx.commit()?;
                if let Ok(mut archive) = storage::database(&root.join(ARCHIVE)) {
                    let _ = ac_agents::source_stream::discard_incomplete(&mut archive, &session);
                }
                return Ok(Some(Duration::from_secs(2)));
            }
            unknown(
                &tx,
                &id,
                None,
                "The later invocation's ancestry or source could not be verified",
            )?;
        }
        Ok(None) => unreachable!(),
    }
    tx.commit()?;
    Ok(Some(Duration::from_millis(10)))
}

fn unknown(db: &Connection, id: &str, head: Option<&str>, reason: &str) -> Result<()> {
    let digest = storage::digest(serde_json::to_string(&(id, head, reason))?.as_bytes());
    db.execute("UPDATE workspace_terminal_followups SET state='unknown',head_digest=?2,source_digest=?3,reason=?4 WHERE id=?1 AND state='pending'",params![id,head,digest,reason])?;
    Ok(())
}

fn capture(
    root: &Path,
    actor: &str,
    session: &str,
    prior: &str,
    later: &str,
    transcript: &str,
    command: &str,
) -> Result<Option<(String, Option<ac_agents::Event>, bool)>> {
    let path = ac_agents::source_stream::local_path(session, Path::new(transcript))?;
    let mut archive = storage::database(&root.join(ARCHIVE))?;
    ac_agents::source_stream::start(&mut archive, &path, session, later)?;
    let mut head = None;
    for _ in 0..16 {
        let (_, _, digest) = ac_agents::source_stream::advance(&mut archive, &path)?;
        if digest.is_some() {
            head = digest;
            break;
        }
    }
    let Some(head) = head else { return Ok(None) };
    let prefix =
        ac_agents::source_stream::descendant_inputs(&archive, session, later, prior, &head)?;
    if prefix.command_digest != command {
        return Err("Later command does not match its hook receipt".into());
    }
    if prefix.events.is_empty() && !prefix.input_unknown {
        return Ok(Some((head, None, false)));
    }
    let count = prefix.events.len();
    let input_unknown = prefix.input_unknown || prefix.nearest_input_unknown;
    let (events, unknown, nearest) =
        source_delivery::classify(root, actor, session, prefix.events)?;
    let event = if input_unknown || count > 1 {
        None
    } else {
        events
            .into_iter()
            .find(|event| nearest.as_deref() == Some(event.id.as_str()))
    };
    let text_only = event.as_ref().is_some_and(|event| {
        event
            .content
            .iter()
            .all(|part| part["type"] == "text" && part["text"].is_string())
    });
    let sendable = super::generated::followup_sendable(
        true,
        event.is_some(),
        !input_unknown && count == 1 && text_only,
        false,
    );
    let partial = unknown || !sendable;
    Ok(Some((head, if sendable { event } else { None }, partial)))
}

/// Atomically hand one complete bounded observation to its own recipient.
pub(crate) fn hand(
    db: &mut Connection,
    root: &Path,
    actor: &str,
    provider: &str,
    limit: u64,
) -> Result<Option<String>> {
    let tx = journal::store::begin(db)?;
    let session = super::store::load_session(&tx, actor)?;
    if session.provider_session != provider {
        return Err("The hook session does not match this credential".into());
    }
    let row: Option<(String,String,String,Option<String>,String)> = tx.query_row("SELECT f.id,f.task,f.state,f.source,f.source_digest FROM workspace_terminal_followups f JOIN workspace_terminal_followup_receivers r ON r.followup=f.id WHERE r.session=?1 AND f.state IN ('ready','unknown') AND (r.acknowledged_digest IS NULL OR r.acknowledged_digest!=f.source_digest) ORDER BY f.rowid LIMIT 1",[actor],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?))).optional()?;
    let Some((id, task, state, source, digest)) = row else {
        return Ok(None);
    };
    let text = if state == "ready" {
        if !verify_source(&tx, root, &id)? {
            return Err("Follow-up source could not be reverified".into());
        }
        let source = source.ok_or("A ready follow-up has no source")?;
        if storage::digest(source.as_bytes()) != digest {
            return Err("Follow-up source is damaged".into());
        }
        let event: ac_agents::Event = serde_json::from_str(&source)?;
        if event
            .content
            .iter()
            .any(|part| part["type"] != "text" || !part["text"].is_string())
        {
            return Err("Follow-up attachment coverage is unknown".into());
        }
        let body = event
            .content
            .iter()
            .filter_map(|part| part["text"].as_str())
            .collect::<Vec<_>>()
            .join("\n");
        format!(
            "Later terminal context for {task}; relevance is unverified and earlier context may be unknown. Source event: {}\n{body}\n",
            event.id
        )
    } else {
        if !verify_unknown(&tx, &id)? {
            return Err("Unknown follow-up status is damaged".into());
        }
        format!(
            "Later terminal context for {task} could not be verified; contents and relevance are unknown.\n"
        )
    };
    if text.len() > usize::try_from(limit)? {
        return Ok(Some(format!(
            "Later terminal context for {task} exceeds this hook's limit. Read it using `ac workspace task-followup ENDPOINT CREDENTIAL {task} {id}` and acknowledge its exact head and digest after reading. It remains pending.\n"
        )));
    }
    if !super::generated::followup_ack_allowed(true, true, true, true) {
        return Ok(None);
    }
    tx.execute("UPDATE workspace_terminal_followup_receivers SET acknowledged_digest=?3 WHERE followup=?1 AND session=?2",params![id,actor,digest])?;
    tx.commit()?;
    Ok(Some(text))
}

pub(crate) fn recipients(db: &Connection) -> Result<Vec<String>> {
    Ok(db.prepare("SELECT DISTINCT r.session FROM workspace_terminal_followups f JOIN workspace_terminal_followup_receivers r ON r.followup=f.id WHERE f.state IN ('ready','unknown') AND (r.acknowledged_digest IS NULL OR r.acknowledged_digest!=f.source_digest)")?
        .query_map([],|r|r.get(0))?.collect::<rusqlite::Result<Vec<_>>>()?)
}

pub(crate) fn status(db: &Connection, task: &str) -> Result<Vec<Value>> {
    let mut rows: Vec<Value> = db.prepare("SELECT f.id,f.state,f.head_digest,f.source_digest,f.reason,r.session,r.acknowledged_digest=f.source_digest FROM workspace_terminal_followups f LEFT JOIN workspace_terminal_followup_receivers r ON r.followup=f.id WHERE f.task=?1 AND f.state!='irrelevant' ORDER BY f.rowid")?
        .query_map([task],|r|Ok(json!({"id":r.get::<_,String>(0)?,"state":r.get::<_,String>(1)?,"head":r.get::<_,Option<String>>(2)?,"digest":r.get::<_,Option<String>>(3)?,"reason":r.get::<_,Option<String>>(4)?,"recipient":r.get::<_,Option<String>>(5)?,"acknowledged":r.get::<_,Option<bool>>(6)?})))?.collect::<rusqlite::Result<Vec<_>>>()?;
    if let Some((provider, generation)) = overflow(db, task)? {
        rows.push(json!({"id":"overflow","state":"unknown","head":null,"digest":overflow_digest(task,&provider,generation)?,"reason":"Terminal follow-up storage is full; later input coverage cannot be established"}));
    }
    if let Some((count, last)) = compact::get(db, task)? {
        rows.push(json!({"id":"compacted","state":"unknown","head":null,"digest":compact::digest(task,count,&last)?,"reason":format!("{count} acknowledged follow-up statuses were compacted; their individual history is unavailable")}));
    }
    Ok(rows)
}

/// Retrieve an exact observation only for an enrolled receiver.
pub(crate) fn read(
    db: &Connection,
    root: &Path,
    task: &str,
    id: &str,
    actor: &str,
) -> Result<Value> {
    if id == "overflow" || id == "compacted" {
        let authorized: bool = db.query_row("SELECT EXISTS(SELECT 1 FROM workspace_threads WHERE json_extract(target,'$.kind')='task' AND json_extract(target,'$.id')=?1 AND session=?2) OR EXISTS(SELECT 1 FROM workspace_terminal_followups f JOIN workspace_terminal_followup_receivers r ON r.followup=f.id WHERE f.task=?1 AND r.session=?2)",params![task,actor],|r|r.get(0))?;
        if !authorized {
            return Err("Follow-up is unavailable to this session".into());
        }
        if id == "compacted" {
            let (count, last) = compact::get(db, task)?.ok_or("No compacted history remains")?;
            return Ok(
                json!({"id":id,"task":task,"state":"unknown","head":null,"digest":compact::digest(task,count,&last)?,"source":null,"reason":format!("{count} acknowledged follow-up statuses were compacted; their individual history is unavailable"),"relevance":"unknown"}),
            );
        }
        let (provider, generation) = overflow(db, task)?.ok_or("No overflow remains")?;
        return Ok(
            json!({"id":id,"task":task,"state":"unknown","head":null,"digest":overflow_digest(task,&provider,generation)?,"source":null,"reason":"Terminal follow-up storage is full; later input coverage cannot be established","relevance":"unknown"}),
        );
    }
    let row: Option<ReadRow> = db.query_row("SELECT f.state,f.head_digest,f.source_digest,f.source,f.reason FROM workspace_terminal_followups f JOIN workspace_terminal_followup_receivers r ON r.followup=f.id WHERE f.task=?1 AND f.id=?2 AND r.session=?3",params![task,id,actor],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?))).optional()?;
    let (state, head, digest, source, reason) =
        row.ok_or("Follow-up is unavailable to this session")?;
    if state == "ready" && !verify_source(db, root, id)? {
        return Err("Follow-up source could not be reverified".into());
    }
    if state == "unknown" && !verify_unknown(db, id)? {
        return Err("Unknown follow-up status is damaged".into());
    }
    let event: Option<Value> = match (&state[..], source.as_deref(), digest.as_deref()) {
        ("ready", Some(source), Some(digest)) if storage::digest(source.as_bytes()) == digest => {
            Some(serde_json::from_str(source)?)
        }
        ("ready", _, _) => return Err("Follow-up source is damaged".into()),
        _ => None,
    };
    Ok(
        json!({"id":id,"task":task,"state":state,"head":head,"digest":digest,"source":event,"reason":reason,"relevance":"unknown"}),
    )
}

/// Record an explicit acknowledgment of the exact head and source digest read.
pub(crate) fn acknowledge(
    db: &Connection,
    root: &Path,
    task: &str,
    id: &str,
    actor: &str,
    head: Option<&str>,
    digest: &str,
) -> Result<()> {
    let current = read(db, root, task, id, actor)?;
    let matches_head = current["head"].as_str() == head;
    let matches_digest = current["digest"].as_str() == Some(digest);
    let readable = matches!(current["state"].as_str(), Some("ready" | "unknown"));
    if !super::generated::followup_ack_allowed(true, matches_head, matches_digest, readable) {
        return Err("Follow-up changed or is not yet readable".into());
    }
    if id == "overflow" {
        let (provider, generation) = overflow(db, task)?.ok_or("No overflow remains")?;
        let exists: bool = db.query_row("SELECT EXISTS(SELECT 1 FROM workspace_terminal_followup_overflow_ack WHERE task=?1 AND session=?2 AND provider_session=?3)",params![task,actor,provider],|r|r.get(0))?;
        let size: i64 = db.query_row(
            "SELECT count(*) FROM workspace_terminal_followup_overflow_ack",
            [],
            |r| r.get(0),
        )?;
        if !exists && size >= CAPACITY {
            return Err("Overflow acknowledgment capacity is full".into());
        }
        db.execute("INSERT INTO workspace_terminal_followup_overflow_ack(task,session,provider_session,generation) VALUES(?1,?2,?3,?4) ON CONFLICT(task,session,provider_session) DO UPDATE SET generation=excluded.generation",params![task,actor,provider,generation])?;
        return Ok(());
    }
    if id == "compacted" {
        let (count, _) = compact::get(db, task)?.ok_or("No compacted history remains")?;
        return compact::acknowledge(db, task, actor, count);
    }
    db.execute("UPDATE workspace_terminal_followup_receivers SET acknowledged_digest=?3 WHERE followup=?1 AND session=?2",params![id,actor,digest])?;
    Ok(())
}

fn record_overflow(db: &Connection) -> Result<()> {
    db.execute("INSERT INTO workspace_terminal_followup_overflow(provider_session,generation) VALUES('*',1) ON CONFLICT(provider_session) DO UPDATE SET generation=generation+1",[])?;
    Ok(())
}

fn overflow(db: &Connection, task: &str) -> Result<Option<(String, i64)>> {
    Ok(db.query_row("SELECT o.provider_session,o.generation FROM workspace_tool_claims c JOIN workspace_terminal_followup_overflow o ON o.provider_session IN (c.provider_session,'*') WHERE c.task=?1 ORDER BY o.provider_session LIMIT 1",[task],|r|Ok((r.get(0)?,r.get(1)?))).optional()?)
}

fn overflow_digest(task: &str, provider: &str, generation: i64) -> Result<String> {
    Ok(storage::digest(
        serde_json::to_string(&(task, provider, generation))?.as_bytes(),
    ))
}

/// Revalidate the retained event against its pinned transcript and provenance before use.
fn verify_source(db: &Connection, root: &Path, id: &str) -> Result<bool> {
    let row: (String,String,String,String,String,String,String,String) = db.query_row("SELECT source_actor,provider_session,prior_tool,later_tool,head_digest,command_digest,source_digest,source FROM workspace_terminal_followups WHERE id=?1 AND state='ready'",[id],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?,r.get(5)?,r.get(6)?,r.get(7)?)))?;
    let (actor, session, prior, later, head, command, digest, source) = row;
    if prior != later {
        return Ok(false);
    }
    if storage::digest(source.as_bytes()) != digest {
        return Ok(false);
    }
    let archive = storage::read_database(&root.join(ARCHIVE))?;
    let initial = prior == later;
    let prefix = if initial {
        ac_agents::source_stream::sources(&archive, &session, &later, &head)?
    } else {
        ac_agents::source_stream::descendant_inputs(&archive, &session, &later, &prior, &head)?
    };
    if prefix.command_digest != command
        || prefix.nearest_input_unknown
        || (!initial && (prefix.input_unknown || prefix.events.len() != 1))
    {
        return Ok(false);
    }
    let (events, unknown, nearest) =
        source_delivery::classify(root, &actor, &session, prefix.events)?;
    if unknown && !initial {
        return Ok(false);
    }
    let event = events
        .into_iter()
        .find(|event| nearest.as_deref() == Some(event.id.as_str()));
    Ok(event
        .is_some_and(|event| serde_json::to_string(&event).is_ok_and(|encoded| encoded == source)))
}

fn verify_unknown(db: &Connection, id: &str) -> Result<bool> {
    let (head,reason,digest): (Option<String>,String,String) = db.query_row("SELECT head_digest,reason,source_digest FROM workspace_terminal_followups WHERE id=?1 AND state='unknown'",[id],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?)))?;
    Ok(
        storage::digest(serde_json::to_string(&(id, head.as_deref(), reason.as_str()))?.as_bytes())
            == digest,
    )
}

mod initial;
pub(crate) use initial::{initial_expired, initial_promoted, initial_retry};

#[cfg(test)]
mod tests;
