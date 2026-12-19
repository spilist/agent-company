use super::{Result, types::Thread};
use crate::journal::Source;
use crate::storage;
use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::path::Path;

pub(super) fn candidate_key(
    source: &Source,
    utterance_kind: &str,
    utterance_ref: &str,
    utterance_digest: &str,
) -> String {
    storage::digest(
        format!(
            "{}\n{}\n{}\n{}\n{}\n{}",
            source.session,
            source.event,
            source.snapshot,
            utterance_kind,
            utterance_ref,
            utterance_digest
        )
        .as_bytes(),
    )
}

#[derive(Serialize)]
pub struct PromiseFinding {
    pub id: String,
    pub candidate: String,
    pub status: &'static str,
    pub thread: Option<String>,
    pub source: Source,
    pub source_text: String,
    pub utterance_kind: String,
    pub utterance_ref: String,
    pub utterance_text: String,
    pub evaluator: String,
    pub probability: f64,
    pub classification: String,
    pub recorded_at: String,
    pub command: Option<String>,
    pub disposition_reason: Option<String>,
}

fn current_digest(db: &Connection, comment: &str) -> Result<Option<(String, String, String)>> {
    Ok(db
        .query_row(
            "SELECT c.thread,c.actor,COALESCE((SELECT digest FROM workspace_amendments WHERE comment=c.id ORDER BY sequence DESC LIMIT 1),c.digest)
             FROM workspace_comments c WHERE c.id=?1",
            [comment],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()?)
}

pub(super) fn utterance_valid(
    db: &Connection,
    root: &Path,
    thread: &str,
    utterance: &str,
    session: Option<&str>,
    snapshot: Option<&str>,
) -> Result<bool> {
    if let (Some(session), Some(snapshot)) = (session, snapshot)
        && session != "ac.workspace"
    {
        let archive = storage::read_database(&root.join("conversations.sqlite3"))?;
        let encoded: Option<String> = archive
            .query_row(
                "SELECT e.event_json FROM events e JOIN occurrences o ON o.event_sequence=e.sequence WHERE e.session_id=?1 AND e.event_id=?2 AND o.snapshot=?3 LIMIT 1",
                params![session, utterance, snapshot],
                |r| r.get(0),
            )
            .optional()?;
        return Ok(encoded
            .and_then(|encoded| serde_json::from_str::<crate::conversations::Event>(&encoded).ok())
            .is_some_and(|event| event.role == "assistant"));
    }
    Ok(db.query_row(
        "SELECT EXISTS(SELECT 1 FROM workspace_comments WHERE id=?1 AND thread=?2 AND actor<>'commander')",
        params![utterance, thread],
        |r| r.get(0),
    )?)
}

fn conversation_valid(
    db: &Connection,
    root: &Path,
    archive: Option<&Connection>,
    source: &Source,
    utterance_ref: &str,
    utterance_digest: &str,
    sources: &mut HashMap<(String, String, String), bool>,
) -> bool {
    let Some(archive) = archive else {
        return false;
    };
    let key = (
        source.session.clone(),
        source.event.clone(),
        source.snapshot.clone(),
    );
    let valid = *sources
        .entry(key)
        .or_insert_with(|| crate::journal::intent::streaming_event(db, root, source).is_ok());
    if !valid {
        return false;
    }
    let event: Option<(i64, String)> = archive
        .query_row(
            "SELECT sequence,event_json FROM events WHERE session_id=?1 AND event_id=?2",
            params![source.session, utterance_ref],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .ok()
        .flatten();
    let Some((sequence, encoded)) = event else {
        return false;
    };
    let exists: bool = archive
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM occurrences WHERE snapshot=?1 AND event_sequence=?2)",
            params![source.snapshot, sequence],
            |r| r.get(0),
        )
        .unwrap_or(false);
    if !exists {
        return false;
    }
    serde_json::from_str::<crate::conversations::Event>(&encoded)
        .ok()
        .and_then(|event| serde_json::to_vec(&event.content).ok())
        .is_some_and(|bytes| storage::digest(&bytes) == utterance_digest)
}

pub(super) fn recorded_source(
    db: &Connection,
    source: &Source,
    utterance_ref: &str,
    utterance_text: &str,
    single: bool,
) -> Result<bool> {
    let workspace = source.session == "ac.workspace";
    let promise: bool = if workspace {
        db.query_row(
            "SELECT EXISTS(SELECT 1 FROM workspace_promises p JOIN workspace_comments c ON c.id=p.id LEFT JOIN workspace_promise_utterances pu ON pu.promise=p.id WHERE p.source=?1 AND p.source_digest=?2 AND ((pu.utterance IS NOT NULL AND pu.utterance=?5) OR ?3 OR trim(COALESCE((SELECT body FROM workspace_amendments WHERE comment=p.id ORDER BY sequence DESC LIMIT 1),c.body))=trim(?4)))",
            params![source.event, source.snapshot, single, utterance_text, utterance_ref],
            |r| r.get(0),
        )?
    } else {
        db.query_row(
            "SELECT EXISTS(SELECT 1 FROM workspace_promise_sources ps JOIN workspace_promises p ON p.id=ps.promise JOIN workspace_comments c ON c.id=p.id LEFT JOIN workspace_promise_utterances pu ON pu.promise=p.id WHERE ps.session=?1 AND ps.event=?2 AND ps.snapshot=?3 AND p.source_digest=?3 AND ((pu.utterance IS NOT NULL AND pu.utterance=?6) OR ?4 OR trim(COALESCE((SELECT body FROM workspace_amendments WHERE comment=p.id ORDER BY sequence DESC LIMIT 1),c.body))=trim(?5)))",
            params![
                source.session,
                source.event,
                source.snapshot,
                single,
                utterance_text,
                utterance_ref
            ],
            |r| r.get(0),
        )?
    };
    if promise {
        return Ok(true);
    }
    if workspace
        && db.query_row(
            "SELECT EXISTS(SELECT 1 FROM workspace_message_outcomes o LEFT JOIN workspace_message_outcome_sources os ON os.outcome=o.id WHERE o.source=?1 AND os.source_digest=?4 AND ((o.kind IN ('answered','declined') AND o.reference=?2) OR (?3 AND o.kind='work')))",
            params![source.event, utterance_ref, single, source.snapshot],
            |r| r.get(0),
        )?
    {
        return Ok(true);
    }
    if !single {
        return Ok(false);
    }
    Ok(db.query_row(
        "SELECT EXISTS(SELECT 1 FROM workspace_interpretations WHERE json_extract(document,'$.source.session')=?1 AND json_extract(document,'$.source.event')=?2 AND json_extract(document,'$.source.snapshot')=?3)",
        params![source.session, source.event, source.snapshot],
        |r| r.get(0),
    )?)
}

pub(super) fn dismissed_candidate(db: &Connection, candidate: &str) -> Result<bool> {
    Ok(db.query_row(
        "SELECT EXISTS(SELECT 1 FROM workspace_promise_finding_dispositions WHERE candidate=?1)",
        [candidate],
        |r| r.get(0),
    )?)
}

fn deadline(db: &Connection) -> String {
    db.query_row(
        "SELECT strftime('%Y-%m-%dT%H:%M:%SZ','now','+7 days')",
        [],
        |r| r.get(0),
    )
    .unwrap_or_else(|_| "2099-12-20T00:00:00Z".into())
}

pub(super) fn project(
    db: &Connection,
    root: &Path,
    threads: &[Thread],
    threshold: f64,
) -> Result<Vec<PromiseFinding>> {
    let visible: HashSet<&str> = threads.iter().map(|t| t.id.as_str()).collect();
    let archive = storage::read_database(&root.join("conversations.sqlite3")).ok();
    let mut verified_sources = HashMap::new();
    let mut stmt = db.prepare(
        "SELECT s.id,s.candidate,s.source_session,s.source_event,s.source_snapshot,s.source_text,s.utterance_kind,s.utterance_ref,s.utterance_digest,s.utterance_text,s.thread,s.evaluator,s.classification,s.probability,s.recorded_at,s.single_utterance,
                (SELECT reason FROM workspace_promise_finding_dispositions d WHERE d.candidate=s.candidate ORDER BY d.sequence DESC LIMIT 1)
         FROM workspace_promise_screenings s
         WHERE s.status='done'
         ORDER BY s.recorded_at DESC, s.rowid DESC",
    )?;
    let rows = stmt.query_map([], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, String>(2)?,
            r.get::<_, String>(3)?,
            r.get::<_, String>(4)?,
            r.get::<_, String>(5)?,
            r.get::<_, String>(6)?,
            r.get::<_, String>(7)?,
            r.get::<_, String>(8)?,
            r.get::<_, String>(9)?,
            r.get::<_, Option<String>>(10)?,
            r.get::<_, String>(11)?,
            r.get::<_, Option<String>>(12)?,
            r.get::<_, Option<f64>>(13)?,
            r.get::<_, String>(14)?,
            r.get::<_, i64>(15)?,
            r.get::<_, Option<String>>(16)?,
        ))
    })?;
    let mut findings = Vec::new();
    let mut seen = HashSet::new();
    for row in rows {
        let (
            id,
            candidate,
            source_session,
            source_event,
            source_snapshot,
            source_text,
            utterance_kind,
            utterance_ref,
            utterance_digest,
            utterance_text,
            thread,
            evaluator,
            classification,
            probability,
            recorded_at,
            single,
            disposition_reason,
        ) = row?;
        let source = Source {
            session: source_session,
            event: source_event,
            snapshot: source_snapshot,
        };
        if let Some(thread) = &thread
            && !visible.contains(thread.as_str())
        {
            continue;
        }
        let mut stale = false;
        let mut single_live = single != 0;
        if source.session == "ac.workspace" {
            match current_digest(db, &source.event)? {
                Some((source_thread, source_actor, source_digest)) => {
                    if source_actor != "commander"
                        || source_digest != source.snapshot
                        || thread.as_deref() != Some(source_thread.as_str())
                    {
                        stale = true;
                    }
                    if !stale {
                        match current_digest(db, &utterance_ref)? {
                            Some((_, actor, digest))
                                if actor != "commander" && digest == utterance_digest =>
                            {
                                let sequence: Option<i64> = db
                                    .query_row(
                                        "SELECT sequence FROM workspace_comments WHERE id=?1",
                                        [&source.event],
                                        |r| r.get(0),
                                    )
                                    .optional()?;
                                if let Some(sequence) = sequence {
                                    single_live =
                                        super::promise_candidates::single_workspace_source(
                                            db,
                                            &source_thread,
                                            sequence,
                                        )?;
                                }
                            }
                            _ => stale = true,
                        }
                    }
                }
                None => stale = true,
            }
        } else if !conversation_valid(
            db,
            root,
            archive.as_ref(),
            &source,
            &utterance_ref,
            &utterance_digest,
            &mut verified_sources,
        ) {
            stale = true;
        }
        let probability = probability.unwrap_or(0.0);
        let classification = classification.unwrap_or_else(|| "not_promise".into());
        let recorded = !stale
            && recorded_source(
                db,
                &source,
                &utterance_ref,
                &utterance_text,
                if source.session == "ac.workspace" {
                    single_live
                } else {
                    single != 0
                },
            )?;
        let dismissed = disposition_reason.is_some();
        let fresh = seen.insert(candidate.clone());
        let status = if stale {
            "stale"
        } else if !fresh {
            "superseded"
        } else if recorded {
            "recorded"
        } else if dismissed {
            "dismissed"
        } else if classification == "suppressed" {
            "suppressed"
        } else if classification == "error" {
            "error"
        } else if classification != "promise" || probability < threshold {
            "below_threshold"
        } else {
            "open"
        };
        let command = if status == "open" {
            thread.as_ref().map(|thread| {
                let source_flag = if source.session == "ac.workspace" {
                    format!("--source {}", source.event)
                } else {
                    format!(
                        "--observation {}:{}:{}",
                        source.session, source.event, source.snapshot
                    )
                };
                format!(
                    "ac workspace promise {thread} '{}' {} {source_flag} --utterance {}",
                    utterance_text.replace('\'', "'\\''"),
                    deadline(db),
                    utterance_ref
                )
            })
        } else {
            None
        };
        findings.push(PromiseFinding {
            id,
            candidate,
            status,
            thread,
            source,
            source_text,
            utterance_kind,
            utterance_ref,
            utterance_text,
            evaluator,
            probability,
            classification,
            recorded_at,
            command,
            disposition_reason,
        });
    }
    Ok(findings)
}

pub(super) fn dismiss(
    db: &Connection,
    actor: &str,
    thread: &str,
    finding: &str,
    reason: &str,
    at: &str,
) -> Result<Value> {
    super::operations::nonblank(reason, "Dismissal reason")?;
    let found: Option<(String, Option<String>)> = db
        .query_row(
            "SELECT s.candidate,s.thread FROM workspace_promise_screenings s WHERE s.id=?1 AND s.status='done' AND NOT EXISTS(SELECT 1 FROM workspace_promise_screenings n WHERE n.candidate=s.candidate AND (n.recorded_at>s.recorded_at OR (n.recorded_at=s.recorded_at AND n.rowid>s.rowid)))",
            [finding],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    let Some((candidate, found_thread)) = found else {
        return Err("Finding is not current or does not exist".into());
    };
    if let Some(found_thread) = &found_thread
        && found_thread != thread
    {
        return Err("Finding belongs to another conversation".into());
    }
    db.execute(
        "INSERT INTO workspace_promise_finding_dispositions(candidate,actor,reason,recorded_at) VALUES (?1,?2,?3,?4)",
        params![candidate, actor, reason, at],
    )?;
    Ok(
        json!({"thread":thread,"finding":finding,"status":"dismissed","actor":actor,"reason":reason}),
    )
}

#[derive(Serialize)]
pub struct MessageOutcome {
    thread: String,
    source: String,
    kind: String,
    reference: String,
    reason: Option<String>,
}

pub fn outcomes(db: &Connection, threads: &[Thread]) -> Result<Vec<MessageOutcome>> {
    let mut stmt = db.prepare(
        "SELECT thread,source,kind,reference,reason FROM workspace_message_outcomes ORDER BY rowid",
    )?;
    let rows = stmt.query_map([], |r| {
        Ok(MessageOutcome {
            thread: r.get(0)?,
            source: r.get(1)?,
            kind: r.get(2)?,
            reference: r.get(3)?,
            reason: r.get(4)?,
        })
    })?;
    Ok(super::promises::visible(
        rows.collect::<rusqlite::Result<Vec<_>>>()?,
        threads,
        |p| &p.thread,
    ))
}
