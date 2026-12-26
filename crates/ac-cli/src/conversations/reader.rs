use super::{Conversation, Entry, Event, Result, Source};
use rusqlite::{Connection, Rows};
use std::{collections::HashMap, path::Path};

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
    if version != 3 {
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
    let mut holds: HashMap<i64, Vec<Log>> = HashMap::new();
    let mut held = db.prepare(
        "WITH held AS MATERIALIZED (
             SELECT l.container, s.agent, s.original_path, max(s.records) AS records
             FROM snapshots s JOIN stored_snapshots l ON l.digest = s.digest
             WHERE s.session_id = ?1 GROUP BY l.container, s.agent, s.original_path
         )
         SELECT DISTINCT e.event_sequence, h.agent, h.original_path
         FROM held h JOIN event_lines e ON e.container = h.container AND e.since <= h.records",
    )?;
    let mut rows = held.query([session])?;
    while let Some(row) = rows.next()? {
        let log = (row.get(1)?, row.get(2)?);
        holds.entry(row.get(0)?).or_default().push(log);
    }
    Ok(said
        .into_iter()
        .map(|(sequence, event)| (event, holds.remove(&sequence).unwrap_or_default()))
        .collect())
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Reply {
    pub event: String,
    pub timestamp: String,
    pub text: String,
}

pub(crate) fn replies(
    root: &Path,
    session: &str,
    asked: &[&str],
) -> Result<HashMap<String, String>> {
    Ok(reply_events(root, session, asked)?
        .into_iter()
        .map(|(id, reply)| (id, reply.text))
        .collect())
}

pub(crate) fn reply_events(
    root: &Path,
    session: &str,
    asked: &[&str],
) -> Result<HashMap<String, Reply>> {
    let db = open(root)?;
    supported(&db)?;
    let mut own =
        db.prepare("SELECT event_json FROM events WHERE session_id = ?1 AND event_id = ?2")?;
    let around = |side: &str, order: &str| {
        db.prepare(&format!(
            "SELECT e.event_json FROM events s CROSS JOIN events e NOT INDEXED ON e.sequence {side} s.sequence
             WHERE s.session_id = ?1 AND s.event_id = ?2 AND e.session_id = ?1 ORDER BY e.sequence {order}"
        ))
    };
    let (mut before, mut after) = (around("<", "DESC")?, around(">", "ASC")?);
    let mut replies = HashMap::new();
    for &id in asked {
        let event: String = own.query_row([session, id], |row| row.get(0))?;
        if ac_agents::joins(&serde_json::from_str(&event)?)
            && closing(before.query([session, id])?, true)?.is_some()
        {
            continue;
        }
        if let Some(reply) = closing(after.query([session, id])?, false)? {
            replies.insert(id.to_owned(), reply);
        }
    }
    Ok(replies)
}

fn closing(mut rows: Rows, past_joined: bool) -> Result<Option<Reply>> {
    while let Some(row) = rows.next()? {
        let event: Event = serde_json::from_str(&row.get::<_, String>(0)?)?;
        if event.kind != "message" {
            continue;
        }
        if event.role == "user" {
            if past_joined && ac_agents::joins(&event) {
                continue;
            }
            break;
        }
        let text = super::statements::text(&event);
        if ac_agents::closes(None, &event) && !text.trim().is_empty() {
            return Ok(Some(Reply {
                event: event.id.clone(),
                timestamp: event.timestamp.clone(),
                text,
            }));
        }
    }
    Ok(None)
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
