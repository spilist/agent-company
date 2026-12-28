use super::{Event, Result, open_snapshot};
use rusqlite::{Connection, Rows};
use serde::Serialize;
use std::{collections::HashMap, path::Path};

#[derive(Debug, Serialize)]
pub struct Source {
    pub snapshot: String,
    pub line: i64,
    #[serde(skip)]
    pub agent: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct Entry {
    pub event: Event,
    pub sources: Vec<Source>,
}

#[derive(Debug, Serialize)]
pub struct Conversation {
    pub session: String,
    pub total_events: usize,
    pub first_event: usize,
    pub entries: Vec<Entry>,
}

pub(super) fn instant(timestamp: &str) -> Option<time::OffsetDateTime> {
    time::OffsetDateTime::parse(timestamp, &time::format_description::well_known::Rfc3339).ok()
}

pub fn history(root: &Path, session: &str, around: Option<&str>) -> Result<Conversation> {
    read_view(root, session, around)
}

type Context = (Event, Vec<Event>, Vec<Event>);

pub fn preserved(root: &Path, session: &str, event_id: &str, snapshot: &str) -> Result<Context> {
    open_snapshot(root, snapshot)
        .and_then(|stored| stored.verify(|_| Ok(())))
        .map_err(|error| {
            format!(
                "Preserved source snapshot is damaged ({error}); restore it before adopting intent."
            )
        })?;
    let mut events: Vec<_> = history(root, session, None)?
        .entries
        .into_iter()
        .filter_map(|entry| {
            let cited = |s: Source| (s.snapshot == snapshot).then_some(s);
            let cited = entry.sources.into_iter().find_map(cited)?;
            Some((cited.line, cited.agent, entry.event))
        })
        .collect();
    events.sort_by_key(|(line, ..)| *line);
    let index = events
        .iter()
        .position(|(_, agent, event)| {
            event.id == event_id && ac_agents::citable(agent.as_deref(), event)
        })
        .ok_or("The source must identify a preserved user event in the specified snapshot.")?;
    events.truncate(index + 3);
    let after = events
        .split_off(index + 1)
        .into_iter()
        .map(|(.., event)| event)
        .collect();
    let original = events.pop().ok_or("Preserved source disappeared")?.2;
    let before = events
        .into_iter()
        .skip(index.saturating_sub(2))
        .map(|(.., event)| event)
        .collect();
    Ok((original, before, after))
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

pub(super) fn text(event: &Event) -> String {
    let parts: Vec<&str> = event
        .content
        .iter()
        .filter_map(|part| part["text"].as_str())
        .collect();
    parts.join("\n")
}

pub struct Reply {
    pub event: String,
    pub timestamp: String,
    pub text: String,
}

pub fn replies(root: &Path, session: &str, asked: &[&str]) -> Result<HashMap<String, Reply>> {
    let db = open(root)?;
    supported(&db)?;
    let mut own = db.prepare("SELECT 1 FROM events WHERE session_id = ?1 AND event_id = ?2")?;
    let mut after = db.prepare(
        "SELECT e.event_json FROM events s CROSS JOIN events e NOT INDEXED ON e.sequence > s.sequence
         WHERE s.session_id = ?1 AND s.event_id = ?2 AND e.session_id = ?1 ORDER BY e.sequence ASC",
    )?;
    let mut replies = HashMap::new();
    for &id in asked {
        let _: i64 = own.query_row([session, id], |row| row.get(0))?;
        if let Some(reply) = closing(after.query([session, id])?)? {
            replies.insert(id.to_owned(), reply);
        }
    }
    Ok(replies)
}

fn closing(mut rows: Rows) -> Result<Option<Reply>> {
    while let Some(row) = rows.next()? {
        let event: Event = serde_json::from_str(&row.get::<_, String>(0)?)?;
        if event.kind != "message" {
            continue;
        }
        if event.role == "user" {
            if ac_agents::joins(&event) {
                continue;
            }
            break;
        }
        let text = text(&event);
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
