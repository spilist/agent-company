use super::Result;
use crate::journal::Source;
use crate::storage;
use rusqlite::{Connection, params};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::path::Path;

pub(super) struct Candidate {
    pub source: Source,
    pub source_text: String,
    pub utterance_kind: &'static str,
    pub utterance_ref: String,
    pub utterance_digest: String,
    pub utterance_text: String,
    pub thread: Option<String>,
    pub single_utterance: bool,
}

pub(super) struct Page {
    pub candidates: Vec<Candidate>,
    pub next: i64,
    pub next_amendment: i64,
    pub next_amendment_seq: i64,
}

fn event_text(event: &crate::conversations::Event) -> String {
    let parts: Vec<&str> = event
        .content
        .iter()
        .filter(|part| {
            matches!(
                part["type"].as_str(),
                Some("text" | "input_text" | "output_text")
            )
        })
        .filter_map(|part| part["text"].as_str())
        .collect();
    parts.join("\n")
}

fn message_source(encoded: &str) -> bool {
    serde_json::from_str::<Value>(encoded)
        .ok()
        .and_then(|v| v["kind"].as_str().map(str::to_owned))
        .as_deref()
        == Some("message")
}

pub(super) fn single_workspace_source(
    db: &Connection,
    thread: &str,
    source_seq: i64,
) -> Result<bool> {
    let next: Option<i64> = db.query_row(
        "SELECT MIN(sequence) FROM workspace_comments WHERE thread=?1 AND actor='commander' AND sequence>?2",
        params![thread, source_seq],
        |r| r.get(0),
    )?;
    let upper = next.unwrap_or(i64::MAX);
    let count: i64 = db.query_row(
        "SELECT COUNT(*) FROM workspace_comments c JOIN workspace_sessions s ON s.id=c.actor WHERE c.thread=?1 AND c.sequence>?2 AND c.sequence<?3 AND c.actor<>'controller' AND json_extract(c.source,'$.kind')='message' AND NOT EXISTS(SELECT 1 FROM workspace_promises p WHERE p.id=c.id OR p.resolution=c.id)",
        params![thread, source_seq, upper],
        |r| r.get(0),
    )?;
    Ok(count <= 1)
}

pub(super) fn workspace(
    db: &Connection,
    after: i64,
    after_amendment: i64,
    after_amendment_seq: i64,
    limit: i64,
) -> Result<Page> {
    let speakers: HashSet<String> = db
        .prepare("SELECT id FROM workspace_sessions")?
        .query_map([], |r| r.get::<_, String>(0))?
        .collect::<rusqlite::Result<_>>()?;
    let build = |sequence: i64,
                 id: String,
                 thread: String,
                 actor: String,
                 text: String,
                 digest: String,
                 encoded: String|
     -> Result<Option<Candidate>> {
        if actor == "commander" || actor == "controller" || !speakers.contains(&actor) {
            return Ok(None);
        }
        if !message_source(&encoded) {
            return Ok(None);
        }
        let prior = db.query_row(
            "WITH latest AS (SELECT comment, MAX(sequence) AS seq FROM workspace_amendments GROUP BY comment)
             SELECT c.id,c.sequence,COALESCE(a.body,c.body),COALESCE(a.digest,c.digest),c.source
             FROM workspace_comments c LEFT JOIN latest ON latest.comment=c.id
             LEFT JOIN workspace_amendments a ON a.sequence=latest.seq
             WHERE c.thread=?1 AND c.actor='commander' AND c.sequence<?2
             ORDER BY c.sequence DESC LIMIT 1",
            params![thread, sequence],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, i64>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, String>(4)?,
                ))
            },
        );
        let Ok((source_id, source_sequence, source_text, source_digest, source_encoded)) = prior
        else {
            return Ok(None);
        };
        if !message_source(&source_encoded) {
            return Ok(None);
        }
        let single = single_workspace_source(db, &thread, source_sequence)?;
        Ok(Some(Candidate {
            source: Source {
                session: "ac.workspace".into(),
                event: source_id,
                snapshot: source_digest,
            },
            source_text,
            utterance_kind: "comment",
            utterance_ref: id,
            utterance_digest: digest,
            utterance_text: text,
            thread: Some(thread),
            single_utterance: single,
        }))
    };
    let mut base = db.prepare(
        "WITH latest AS (SELECT comment, MAX(sequence) AS seq FROM workspace_amendments GROUP BY comment)
         SELECT c.sequence,c.id,c.thread,c.actor,COALESCE(a.body,c.body),COALESCE(a.digest,c.digest),c.source
         FROM workspace_comments c LEFT JOIN latest ON latest.comment=c.id
         LEFT JOIN workspace_amendments a ON a.sequence=latest.seq
         WHERE c.sequence>?1 AND c.actor<>'commander' AND c.actor<>'controller'
           AND json_extract(c.source,'$.kind')='message'
           AND EXISTS(SELECT 1 FROM workspace_sessions s WHERE s.id=c.actor)
           AND NOT EXISTS(SELECT 1 FROM workspace_promises p WHERE p.id=c.id OR p.resolution=c.id)
         ORDER BY c.sequence LIMIT ?2",
    )?;
    let mut candidates = Vec::new();
    let mut next = after;
    let rows = base.query_map(params![after, limit], |r| {
        Ok((
            r.get::<_, i64>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, String>(2)?,
            r.get::<_, String>(3)?,
            r.get::<_, String>(4)?,
            r.get::<_, String>(5)?,
            r.get::<_, String>(6)?,
        ))
    })?;
    for row in rows {
        let (sequence, id, thread, actor, text, digest, encoded) = row?;
        next = sequence;
        if let Some(candidate) = build(sequence, id, thread, actor, text, digest, encoded)? {
            candidates.push(candidate);
        }
    }
    let mut amended = db.prepare(
        "WITH latest AS (SELECT comment, MAX(sequence) AS seq FROM workspace_amendments GROUP BY comment),
         cand AS (
           SELECT c.sequence,c.id,c.thread,c.actor,COALESCE(a.body,c.body) AS body,COALESCE(a.digest,c.digest) AS digest,c.source,
             MAX(COALESCE(a.sequence,0),COALESCE((SELECT MAX(a2.sequence) FROM workspace_amendments a2 JOIN workspace_comments c2 ON c2.id=a2.comment WHERE c2.thread=c.thread AND c2.actor='commander' AND c2.sequence<c.sequence),0)) AS change_seq
           FROM workspace_comments c LEFT JOIN latest ON latest.comment=c.id
           LEFT JOIN workspace_amendments a ON a.sequence=latest.seq
           WHERE c.actor<>'commander' AND c.actor<>'controller'
             AND json_extract(c.source,'$.kind')='message'
             AND EXISTS(SELECT 1 FROM workspace_sessions s WHERE s.id=c.actor)
             AND NOT EXISTS(SELECT 1 FROM workspace_promises p WHERE p.id=c.id OR p.resolution=c.id)
         )
         SELECT sequence,id,thread,actor,body,digest,source,change_seq FROM cand
         WHERE change_seq>?1 OR (change_seq=?1 AND sequence>?3)
         ORDER BY change_seq,sequence LIMIT ?2",
    )?;
    let mut next_amendment = after_amendment;
    let mut next_amendment_seq = after_amendment_seq;
    let rows = amended.query_map(params![after_amendment, limit, after_amendment_seq], |r| {
        Ok((
            r.get::<_, i64>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, String>(2)?,
            r.get::<_, String>(3)?,
            r.get::<_, String>(4)?,
            r.get::<_, String>(5)?,
            r.get::<_, String>(6)?,
            r.get::<_, i64>(7)?,
        ))
    })?;
    let mut seen: HashSet<String> = candidates.iter().map(|c| c.utterance_ref.clone()).collect();
    for row in rows {
        let (sequence, id, thread, actor, text, digest, encoded, change_seq) = row?;
        next_amendment = change_seq;
        next_amendment_seq = sequence;
        if seen.contains(&id) {
            continue;
        }
        if let Some(candidate) = build(sequence, id.clone(), thread, actor, text, digest, encoded)?
        {
            seen.insert(id);
            candidates.push(candidate);
        }
    }
    Ok(Page {
        candidates,
        next,
        next_amendment,
        next_amendment_seq,
    })
}

pub(super) fn conversation(db: &Connection, root: &Path, after: i64, limit: i64) -> Result<Page> {
    let archive = root.join("conversations.sqlite3");
    if !archive.exists() {
        return Ok(Page {
            candidates: Vec::new(),
            next: after,
            next_amendment: 0,
            next_amendment_seq: 0,
        });
    }
    let connection = storage::read_database(&archive)?;
    let version: u32 = connection.pragma_query_value(None, "user_version", |r| r.get(0))?;
    if !matches!(version, 1 | 2) {
        return Err("Unsupported conversation schema version".into());
    }
    let mut rows = connection.prepare(
        "SELECT sequence,session_id,event_id FROM events WHERE sequence>?1 ORDER BY sequence LIMIT ?2",
    )?;
    let listed = rows
        .query_map(params![after, limit], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    if listed.is_empty() {
        return Ok(Page {
            candidates: Vec::new(),
            next: after,
            next_amendment: 0,
            next_amendment_seq: 0,
        });
    }
    let mut histories: HashMap<String, crate::conversations::Conversation> = HashMap::new();
    for (_, session, _) in &listed {
        if !histories.contains_key(session) {
            let history = crate::conversations::history(root, session, None)?;
            histories.insert(session.clone(), history);
        }
    }
    let thread = super::duty::main_conversation(db).ok().flatten();
    let mut candidates = Vec::new();
    let mut next = after;
    for (sequence, session, event_id) in listed {
        next = sequence;
        let Some(history) = histories.get(&session) else {
            continue;
        };
        let Some(index) = history
            .entries
            .iter()
            .position(|entry| entry.event.id == event_id)
        else {
            continue;
        };
        let assistant = &history.entries[index];
        if assistant.event.role != "assistant" {
            continue;
        }
        let text = event_text(&assistant.event);
        if text.trim().is_empty() {
            continue;
        }
        for prior_index in (0..index).rev() {
            let prior = &history.entries[prior_index];
            if prior.event.role != "user" {
                continue;
            }
            let mut matched = None;
            for occurrence in &prior.sources {
                if !crate::conversations::citable(occurrence.agent.as_deref(), &prior.event) {
                    continue;
                }
                if !assistant
                    .sources
                    .iter()
                    .any(|other| other.snapshot == occurrence.snapshot)
                {
                    continue;
                }
                let source = Source {
                    session: session.clone(),
                    event: prior.event.id.clone(),
                    snapshot: occurrence.snapshot.clone(),
                };
                if crate::journal::intent::preserved(db, root, &source).is_ok() {
                    matched = Some(source);
                    break;
                }
            }
            let Some(source) = matched else {
                continue;
            };
            let next_user = history.entries[prior_index + 1..]
                .iter()
                .position(|entry| entry.event.role == "user")
                .map(|offset| prior_index + 1 + offset)
                .unwrap_or(history.entries.len());
            let count = history.entries[prior_index + 1..next_user]
                .iter()
                .filter(|entry| {
                    entry.event.role == "assistant" && !event_text(&entry.event).trim().is_empty()
                })
                .count();
            candidates.push(Candidate {
                source,
                source_text: event_text(&prior.event),
                utterance_kind: "conversation",
                utterance_ref: assistant.event.id.clone(),
                utterance_digest: storage::digest(&serde_json::to_vec(&assistant.event.content)?),
                utterance_text: text,
                thread: thread.clone(),
                single_utterance: count <= 1,
            });
            break;
        }
    }
    Ok(Page {
        candidates,
        next,
        next_amendment: 0,
        next_amendment_seq: 0,
    })
}
