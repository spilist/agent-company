use super::{Conversation, Entry, Event, Result, Source, sources};
use rusqlite::Connection;
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{LazyLock, Mutex},
};

pub(super) fn instant(timestamp: &str) -> Option<time::OffsetDateTime> {
    time::OffsetDateTime::parse(timestamp, &time::format_description::well_known::Rfc3339).ok()
}

pub fn history(root: &Path, session: &str, around: Option<&str>) -> Result<Conversation> {
    read_view(root, session, around)
}

fn open(root: &Path) -> Result<Connection> {
    Ok(crate::storage::read_database(
        &root.join("conversations.sqlite3"),
    )?)
}

fn supported(db: &Connection) -> Result<()> {
    let version: u32 = db.pragma_query_value(None, "user_version", |row| row.get(0))?;
    if !matches!(version, 2 | 3) {
        return Err(format!("unsupported conversation schema version {version}").into());
    }
    Ok(())
}

type Log = (Option<String>, Option<String>);

pub(super) fn said(root: &Path, session: &str) -> Result<Vec<(Event, Vec<Log>)>> {
    let mut connection = open(root)?;
    let db = connection.transaction()?;
    supported(&db)?;
    let mut said = db
        .prepare(
            "SELECT sequence, event_json FROM events WHERE session_id = ?1
             AND json_extract(event_json,'$.role') = 'user'
             AND json_extract(event_json,'$.kind') = 'message' ORDER BY sequence",
        )?
        .query_map([session], |row| Ok((row.get(0)?, row.get(1)?)))?
        .map(|row| {
            let (sequence, encoded): (i64, String) = row?;
            Ok((sequence, serde_json::from_str::<Event>(&encoded)?))
        })
        .collect::<Result<Vec<_>>>()?;
    if said.is_empty() {
        drop(db);
        history(root, session, None)?;
        return Ok(Vec::new());
    }
    said.sort_by_cached_key(|(_, event)| instant(&event.timestamp));
    let logs = db
        .prepare("SELECT DISTINCT agent, original_path FROM snapshots WHERE session_id = ?1")?
        .query_map([session], |row| Ok((row.get(0)?, row.get(1)?)))?
        .collect::<rusqlite::Result<Vec<Log>>>()?;
    let mut holds = db.prepare(
        "SELECT 1 FROM occurrences o JOIN snapshots s ON s.digest = o.snapshot
         WHERE o.event_sequence = ?1 AND s.agent IS ?2 AND s.original_path IS ?3",
    )?;
    said.into_iter()
        .map(|(sequence, event)| {
            let mut of = Vec::new();
            for (agent, path) in &logs {
                if holds.exists((sequence, agent, path))? {
                    of.push((agent.clone(), path.clone()));
                }
            }
            Ok((event, of))
        })
        .collect()
}

type Prompt = (PathBuf, String, String);
static SETTLED: LazyLock<Mutex<HashMap<Prompt, Option<String>>>> = LazyLock::new(Default::default);

pub(crate) fn replies(
    root: &Path,
    session: &str,
    asked: &[&str],
) -> Result<HashMap<String, String>> {
    let prompt = |id: &str| (root.to_owned(), session.to_owned(), id.to_owned());
    let mut replies = HashMap::new();
    let mut open_ids = Vec::new();
    {
        let settled = SETTLED.lock().map_err(|_| "The reply cache failed")?;
        for &id in asked {
            match settled.get(&prompt(id)) {
                Some(reply) => replies.extend(reply.clone().map(|text| (id.to_owned(), text))),
                None => open_ids.push(id),
            }
        }
    }
    if open_ids.is_empty() {
        return Ok(replies);
    }
    let db = open(root)?;
    supported(&db)?;
    let logs = db
        .prepare(
            "SELECT s.agent, s.digest, l.container FROM source_heads h
             JOIN snapshots s ON s.digest = h.snapshot JOIN stored_snapshots l ON l.digest = s.digest
             WHERE s.session_id = ?1 AND s.agent IS NOT NULL ORDER BY s.rowid DESC",
        )?
        .query_map([session], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?
        .collect::<rusqlite::Result<Vec<(String, String, i64)>>>()?;
    let mut holds = db.prepare(
        "SELECT 1 FROM events v JOIN event_lines e ON e.event_sequence = v.sequence
         WHERE v.session_id = ?1 AND v.event_id = ?2 AND e.container = ?3",
    )?;
    for (agent, digest, container) in logs {
        let mut rest = Vec::new();
        for &id in open_ids.iter().filter(|id| !replies.contains_key(**id)) {
            if holds.exists((session, id, container))? {
                rest.push(id);
            }
        }
        let Some(agent) = ac_agents::agent(&agent).filter(|_| !rest.is_empty()) else {
            continue;
        };
        let log = sources::open_in(&db, &root.join("sources"), &digest)?;
        replies.extend(agent.replies(&log.file, log.length, &rest)?);
    }
    let mut settled = SETTLED.lock().map_err(|_| "The reply cache failed")?;
    let newer_answered = asked.iter().position(|id| replies.contains_key(*id));
    for (at, &id) in asked.iter().enumerate() {
        let reply = replies.get(id);
        if reply.is_some() || newer_answered.is_some_and(|newer| at > newer) {
            settled.insert(prompt(id), reply.cloned());
        }
    }
    Ok(replies)
}

fn read_view(root: &Path, session: &str, around: Option<&str>) -> Result<Conversation> {
    let mut connection = open(root)?;
    let transaction = connection.transaction()?;
    supported(&transaction)?;
    let mut query = transaction.prepare(
        "SELECT sequence, event_json FROM events WHERE session_id = ?1 ORDER BY sequence",
    )?;
    let rows = query.query_map([session], |row| {
        Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
    })?;
    let mut entries = Vec::new();
    for row in rows {
        let (sequence, encoded) = row?;
        let event: Event = serde_json::from_str(&encoded)?;
        let mut sources = transaction.prepare(
            "SELECT o.snapshot, o.line, s.agent FROM occurrences o JOIN snapshots s ON s.digest = o.snapshot WHERE o.event_sequence = ?1 ORDER BY o.snapshot, o.line",
        )?;
        let sources = sources
            .query_map([sequence], |row| {
                Ok(Source {
                    snapshot: row.get(0)?,
                    line: row.get(1)?,
                    agent: row.get(2)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        entries.push(Entry { event, sources });
    }
    entries.sort_by_cached_key(|entry| instant(&entry.event.timestamp));
    if entries.is_empty() {
        return Err(format!("no preserved conversation for session {session}").into());
    }
    let total_events = entries.len();
    let first_event = if let Some(id) = around {
        let index = entries
            .iter()
            .position(|entry| entry.event.id == id)
            .ok_or_else(|| format!("event {id} is not present in session {session}"))?;
        let first = index.saturating_sub(2);
        entries.truncate((index + 3).min(total_events));
        entries.drain(..first);
        first + 1
    } else {
        1
    };
    Ok(Conversation {
        session: session.into(),
        total_events,
        first_event,
        entries,
    })
}
