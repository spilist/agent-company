//! Fenced terminal source captures and scoped access to their verified suffixes.
use super::{Result, origin};
use crate::{journal, storage};
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Value, json};
use std::{path::Path, time::Duration};

const ARCHIVE: &str = "terminal-source.sqlite3";
type Claim = (String, String, String, String, String, String);
type PageClaim = (
    String,
    String,
    String,
    String,
    Option<String>,
    Option<String>,
);

/// Upgrade retained capture storage once at controller startup, before read-only pages open it.
pub fn prepare(root: &Path) -> Result<()> {
    let path = root.join(ARCHIVE);
    if path.exists() {
        let mut archive = storage::database(&path)?;
        ac_agents::source_stream::prepare(&mut archive)?;
    }
    Ok(())
}

/// Wait briefly for capture and retrieve every page under the same pinned head.
pub fn read_all(endpoint: &str, credential: &Path, task: &str) -> Result<Value> {
    let started = std::time::Instant::now();
    let mut offset = 0usize;
    let mut head: Option<String> = None;
    let mut coverage: Option<String> = None;
    let mut nearest_input: Option<Value> = None;
    let mut pages = Vec::new();
    let mut partial = false;
    loop {
        let response = super::client::call(
            endpoint,
            credential,
            &format!("task-sources/{task}?offset={offset}"),
            None,
        )?;
        let state = response["state"].as_str().unwrap_or("unknown").to_owned();
        if state == "pending" && started.elapsed() < Duration::from_secs(120) {
            std::thread::sleep(Duration::from_secs(2));
            continue;
        }
        if state == "pending" {
            let notice = super::client::json_call(
                endpoint,
                credential,
                &format!("task-sources/{task}/timeout"),
                Some(&json!({})),
            )?;
            if notice["state"] != "pending" {
                continue;
            }
            return Ok(
                json!({"task":task,"state":"unknown","request_identification":"unknown","future_monitoring_unknown":true,"reason":"Source capture was still pending after two minutes","followups":notice["followups"]}),
            );
        }
        if !matches!(state.as_str(), "ready" | "partial") {
            return Ok(response);
        }
        partial |= state == "partial";
        let current = response["head"]
            .as_str()
            .ok_or("Source page lacks its pinned head")?;
        if head.as_deref().is_some_and(|v| v != current) {
            return Err("Source head changed while reading; context remains incomplete".into());
        }
        head = Some(current.to_owned());
        let current_coverage = response["coverage"]
            .as_str()
            .ok_or("Source page lacks its coverage digest")?;
        if coverage.as_deref().is_some_and(|v| v != current_coverage) {
            return Err(
                "Source attribution changed while reading; context remains incomplete".into(),
            );
        }
        coverage = Some(current_coverage.to_owned());
        let current_nearest = response
            .get("nearest_verified_input")
            .ok_or("Source page lacks its nearest-input identity")?;
        if nearest_input.as_ref().is_some_and(|v| v != current_nearest) {
            return Err(
                "Nearest source input changed while reading; context remains incomplete".into(),
            );
        }
        nearest_input = Some(current_nearest.clone());
        let next = response["next_offset"].as_u64();
        pages.push(response);
        if serde_json::to_vec(&pages)?.len() > 16 * 1024 * 1024 {
            return Err("Source retrieval exceeded its bound; context remains incomplete".into());
        }
        let Some(next) = next else {
            return Ok(
                json!({"task":task,"state":if partial {"partial"} else {"ready"},"request_identification":"unknown","future_monitoring_unknown":true,"head":head,"pages":pages}),
            );
        };
        let next = usize::try_from(next)?;
        if next <= offset {
            return Err("Source cursor did not advance; context remains incomplete".into());
        }
        offset = next;
    }
}

/// Advance one authorized pending capture. A failed capture remains visibly unknown; no
/// partial or mismatched bytes are ever published as a source.
pub fn tick(root: &Path) -> Result<Option<Duration>> {
    {
        let mut db = storage::database(&root.join("journal.sqlite3"))?;
        let tx = journal::store::begin(&mut db)?;
        let expired: Vec<String> = tx.prepare("SELECT c.task FROM workspace_tool_claims c WHERE c.state='pending' AND NOT EXISTS(SELECT 1 FROM workspace_tool_receipts r WHERE r.token=c.invocation_token AND (r.closed=1 OR r.expires_at>=unixepoch('now')))")?.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
        for task in &expired {
            super::terminal_followup::initial_expired(&tx, task)?;
        }
        tx.execute("UPDATE workspace_tool_claims SET state='unknown',reason='The paired tool completion was not observed' WHERE state='pending' AND NOT EXISTS(SELECT 1 FROM workspace_tool_receipts r WHERE r.token=workspace_tool_claims.invocation_token AND (r.closed=1 OR r.expires_at>=unixepoch('now')))", [])?;
        tx.commit()?;
    }
    let db = storage::read_database(&root.join("journal.sqlite3"))?;
    let claim: Option<Claim> = db.query_row("SELECT c.task,c.actor,c.provider_session,c.tool_id,c.transcript,c.command_digest FROM workspace_tool_claims c JOIN workspace_tool_receipts r ON r.token=c.invocation_token WHERE c.state='pending' AND (r.closed=1 OR r.expires_at>=unixepoch('now')) ORDER BY c.rowid LIMIT 1", [], |r| Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?,r.get(5)?))).optional()?;
    let Some((task, actor, session, tool, transcript, command)) = claim else {
        drop(db);
        return super::terminal_followup::tick(root);
    };
    let prior: Option<String> = db.query_row("SELECT older.head_digest FROM workspace_tool_claims current JOIN workspace_tool_claims older ON older.invocation_token=current.invocation_token AND older.task!=current.task AND older.actor=current.actor AND older.provider_session=current.provider_session AND older.tool_id=current.tool_id AND older.command_digest=current.command_digest JOIN workspace_tool_receipts r ON r.token=current.invocation_token WHERE current.task=?1 AND current.state='pending' AND (r.closed=1 OR r.expires_at>=unixepoch('now')) AND older.state IN ('ready','partial') AND older.head_digest IS NOT NULL ORDER BY older.rowid LIMIT 1", [&task], |r| r.get(0)).optional()?;
    drop(db);
    if let Some(head) = prior {
        let partial = storage::read_database(&root.join(ARCHIVE))
            .ok()
            .and_then(|archive| {
                ac_agents::source_stream::sources(&archive, &session, &tool, &head).ok()
            })
            .and_then(|prefix| {
                if prefix.command_digest != command {
                    return None;
                }
                classify(root, &actor, &session, prefix.events)
                    .ok()
                    .map(|(_, unknown, _)| {
                        prefix.earlier_unknown || prefix.input_unknown || unknown
                    })
            });
        promote(root, &task, &head, partial)?;
        return Ok(Some(Duration::from_millis(10)));
    }
    let outcome = capture(root, &actor, &session, &tool, &transcript, &command);
    match outcome {
        Ok(None) => Ok(Some(Duration::from_millis(10))),
        Ok(Some((head, partial))) => {
            promote(root, &task, &head, Some(partial))?;
            Ok(Some(Duration::from_millis(10)))
        }
        Err(_) => {
            // A changed source or crash leaves a retained prefix, never a claimed success.
            // Drop only the incomplete attempt so another capture can make progress.
            if root.join(ARCHIVE).exists()
                && let Ok(mut archive) = storage::database(&root.join(ARCHIVE))
            {
                let _ = ac_agents::source_stream::discard_incomplete(&mut archive, &session);
            }
            let mut db = storage::database(&root.join("journal.sqlite3"))?;
            let tx = journal::store::begin(&mut db)?;
            let active: bool = tx.query_row("SELECT EXISTS(SELECT 1 FROM workspace_tool_claims c JOIN workspace_tool_receipts r ON r.token=c.invocation_token WHERE c.task=?1 AND c.state='pending' AND r.closed=0 AND r.expires_at>=unixepoch('now'))", [&task], |r| r.get(0))?;
            if active {
                tx.commit()?;
                return Ok(Some(Duration::from_secs(2)));
            }
            super::terminal_followup::initial_expired(&tx, &task)?;
            tx.execute("UPDATE workspace_tool_claims SET state='unknown',reason='Transcript capture or attribution could not be verified' WHERE task=?1 AND state='pending'", [&task])?;
            tx.commit()?;
            Ok(Some(Duration::from_millis(10)))
        }
    }
}

fn promote(root: &Path, task: &str, head: &str, partial: Option<bool>) -> Result<()> {
    let mut db = storage::database(&root.join("journal.sqlite3"))?;
    let tx = journal::store::begin(&mut db)?;
    let fenced: bool = tx.query_row("SELECT EXISTS(SELECT 1 FROM workspace_tool_claims c JOIN workspace_tool_receipts r ON r.token=c.invocation_token WHERE c.task=?1 AND c.state='pending' AND (r.closed=1 OR r.expires_at>=unixepoch('now')))", [task], |r| r.get(0))?;
    let verified = partial.is_some();
    if super::generated::tool_promotion_allowed(fenced, verified, verified, verified, true) {
        super::terminal_followup::initial_retry(&tx, task)?;
        let partial = partial.unwrap_or(true);
        tx.execute("UPDATE workspace_tool_claims SET state=?2,head_digest=?3,reason=?4 WHERE task=?1 AND state='pending'", params![task, if partial {"partial"} else {"ready"}, head, if partial {Some("Earlier input or sender attribution is unknown")} else {None}])?;
    } else if fenced {
        tx.execute("UPDATE workspace_tool_claims SET state='unknown',reason='The pinned context could not be verified' WHERE task=?1 AND state='pending'", [task])?;
    }
    tx.commit()?;
    super::terminal_followup::initial_promoted(root, task)?;
    Ok(())
}

fn capture(
    root: &Path,
    actor: &str,
    session: &str,
    tool: &str,
    transcript: &str,
    command: &str,
) -> Result<Option<(String, bool)>> {
    let path = ac_agents::source_stream::local_path(session, Path::new(transcript))?;
    let mut archive = storage::database(&root.join(ARCHIVE))?;
    ac_agents::source_stream::start(&mut archive, &path, session, tool)?;
    let mut result = None;
    for _ in 0..16 {
        let (_, _, digest) = ac_agents::source_stream::advance(&mut archive, &path)?;
        if digest.is_some() {
            result = digest;
            break;
        }
    }
    let Some(head) = result else { return Ok(None) };
    let prefix = ac_agents::source_stream::sources(&archive, session, tool, &head)?;
    if prefix.command_digest != command {
        return Err("Tool command does not match the hook receipt".into());
    }
    let (_, unknown, _) = classify(root, actor, session, prefix.events)?;
    Ok(Some((
        head,
        prefix.earlier_unknown || prefix.input_unknown || unknown,
    )))
}

pub(crate) fn classify(
    root: &Path,
    actor: &str,
    session: &str,
    events: Vec<ac_agents::Event>,
) -> Result<(Vec<ac_agents::Event>, bool, Option<String>)> {
    let db = storage::read_database(&root.join("journal.sqlite3"))?;
    let engine: String = db.query_row("SELECT json_extract(document,'$.engine') FROM workspace_sessions WHERE id=?1 AND json_extract(document,'$.provider_session')=?2", params![actor,session], |r| r.get(0))?;
    let latest = events
        .last()
        .filter(|e| e.kind == "message" && e.role == "user")
        .map(|e| e.id.clone());
    let events: Vec<_> = events
        .into_iter()
        .filter(|e| e.kind == "message" && e.role == "user")
        .collect();
    let texts: Vec<String> = events
        .iter()
        .map(|e| {
            e.content
                .iter()
                .filter_map(|p| p["text"].as_str())
                .collect::<Vec<_>>()
                .join("\n")
        })
        .collect();
    let (read, mentions) = super::delivery_mentions(root, session, &texts)?;
    if !read {
        return Err("Delivery provenance unavailable".into());
    }
    let rows: Vec<_> = events
        .iter()
        .zip(mentions)
        .map(|(event, mentions)| {
            let m = ac_agents::marks(Some(&engine), event);
            origin::Row {
                person: m.person,
                marked: origin::marked(m.automated, m.meta, m.summary, m.sidechain, m.headless),
                mentions,
            }
        })
        .collect();
    // Headless input may carry a human's submitted text but its sender is not established.
    let mut unknown = events
        .iter()
        .any(|event| ac_agents::marks(Some(&engine), event).headless);
    let messages: Vec<_> = events
        .into_iter()
        .zip(super::attribute_all(&rows))
        .filter_map(|(event, sender)| match sender {
            origin::Sender::Person if ac_agents::citable(Some(&engine), &event) => Some(event),
            origin::Sender::Person => {
                unknown = true;
                None
            }
            origin::Sender::Unknown => {
                unknown = true;
                None
            }
            _ => None,
        })
        .collect();
    let unknown = unknown || messages.is_empty();
    // Never substitute an older human event when the nearest input is unverified or automated.
    let nearest = latest.filter(|id| messages.iter().any(|event| &event.id == id));
    Ok((messages, unknown, nearest))
}

fn authorized(db: &Connection, actor: &str, task: &str) -> Result<bool> {
    let (assignee, consumer): (bool, bool) = db.query_row("SELECT EXISTS(SELECT 1 FROM workspace_threads w WHERE json_extract(w.target,'$.kind')='task' AND json_extract(w.target,'$.id')=?1 AND w.session=?2), EXISTS(SELECT 1 FROM tasks t WHERE t.id=?1 AND json_extract(t.document,'$.revisions[#-1].consumer')=?2)", params![task,actor], |r| Ok((r.get(0)?,r.get(1)?)))?;
    Ok(super::generated::tool_source_access(
        actor == "commander",
        super::lifecycle::main_session(db)?.as_deref() == Some(actor),
        assignee,
        consumer,
    ))
}

/// Read the whole retained suffix, 50 events per page. An oversized page remains unknown.
pub fn page(root: &Path, actor: &str, task: &str, offset: usize) -> Result<Value> {
    let db = storage::read_database(&root.join("journal.sqlite3"))?;
    if !authorized(&db, actor, task)? {
        return Err("Source access is restricted to this task's participants".into());
    }
    let followups = super::terminal_followup::status(&db, task)?;
    let claim: Option<PageClaim> = db.query_row("SELECT state,actor,provider_session,tool_id,head_digest,reason FROM workspace_tool_claims WHERE task=?1", [task], |r| Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?,r.get(5)?))).optional()?;
    let Some((state, source_actor, session, tool, head, reason)) = claim else {
        return Ok(
            json!({"task":task,"state":"unknown","request_identification":"unknown","future_monitoring_unknown":true,"reason":super::source_capture::missing_reason(&db,task)?.unwrap_or_else(|| "No tool receipt was associated with this work".into()),"followups":followups}),
        );
    };
    if !matches!(state.as_str(), "ready" | "partial") {
        return Ok(
            json!({"task":task,"state":state,"request_identification":"unknown","future_monitoring_unknown":true,"reason":reason,"followups":followups}),
        );
    }
    let head = head.ok_or("Verified capture is missing its pinned head")?;
    let archive = storage::read_database(&root.join(ARCHIVE))?;
    let prefix = ac_agents::source_stream::sources(&archive, &session, &tool, &head)?;
    let (mut events, unknown, nearest) = classify(root, &source_actor, &session, prefix.events)?;
    let full_access = super::generated::tool_source_full_access(
        actor == "commander",
        super::lifecycle::main_session(&db)?.as_deref() == Some(actor),
    );
    let nearest_verified_input = if prefix.nearest_input_unknown {
        None
    } else {
        nearest
            .as_ref()
            .map(|event| json!({"session":session,"event":event}))
    };
    let nearest_unavailable = !full_access && (nearest.is_none() || prefix.nearest_input_unknown);
    if !full_access {
        events
            .retain(|event| !nearest_unavailable && nearest.as_deref() == Some(event.id.as_str()));
    }
    let coverage = storage::digest(&serde_json::to_vec(&(
        unknown,
        prefix.earlier_unknown,
        prefix.input_unknown,
        prefix.nearest_input_unknown,
        full_access,
        nearest_unavailable,
        &nearest_verified_input,
        &events,
    ))?);
    if offset > events.len() {
        return Err("Source cursor exceeds the pinned input count".into());
    }
    let end = super::source_page::end(&events, offset)?;
    let page = &events[offset..end];
    Ok(
        json!({"task":task,"state":if unknown || prefix.earlier_unknown || prefix.input_unknown || !full_access {"partial"} else {"ready"},"request_identification":"unknown","future_monitoring_unknown":true,"nearest_verified_input":nearest_verified_input,"head":head,"coverage":coverage,"earlier_unknown":prefix.earlier_unknown,"origin_unknown":unknown || prefix.input_unknown,"earlier_access_incomplete":!full_access,"nearest_input_unavailable":nearest_unavailable,"cross_session_unknown":true,"scope":if full_access {"This provider session's verified ancestry only; other sessions and task relevance remain unknown. The mission authority source is not an identified request."} else {"Only the nearest input is available when its human origin is verified. Earlier inputs, other sessions and task relevance remain unknown."},"messages":page,"next_offset":if end<events.len(){Some(end)}else{None},"count":events.len(),"followups":followups}),
    )
}

/// A worker who times out persists the uncertainty before proceeding or reporting.
pub fn timeout(root: &Path, actor: &str, task: &str) -> Result<Value> {
    let mut db = storage::database(&root.join("journal.sqlite3"))?;
    let tx = journal::store::begin(&mut db)?;
    if !authorized(&tx, actor, task)? {
        return Err("Source access is restricted to this task's participants".into());
    }
    let assigned: bool = tx.query_row("SELECT EXISTS(SELECT 1 FROM workspace_threads WHERE json_extract(target,'$.kind')='task' AND json_extract(target,'$.id')=?1 AND session=?2)", params![task,actor], |r| r.get(0))?;
    let state: Option<String> = tx
        .query_row(
            "SELECT state FROM workspace_tool_claims WHERE task=?1",
            [task],
            |r| r.get(0),
        )
        .optional()?;
    let pending = state.as_deref() == Some("pending");
    if super::generated::tool_source_timeout_allowed(assigned, pending) {
        super::terminal_followup::initial_expired(&tx, task)?;
    }
    let followups = super::terminal_followup::status(&tx, task)?;
    tx.commit()?;
    Ok(json!({"state":state.unwrap_or_else(||"unknown".into()),"followups":followups}))
}

#[cfg(test)]
mod tests;
