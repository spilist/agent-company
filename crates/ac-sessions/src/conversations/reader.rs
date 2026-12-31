use super::{Event, Result, open_snapshot};
use rusqlite::{Connection, OptionalExtension, Rows, params, params_from_iter};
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
    let mut connection = open(root)?;
    let transaction = connection.transaction()?;
    supported(&transaction)?;
    let target: Option<(String, i64, Option<String>)> = transaction
        .query_row(
            "SELECT e.event_json, min(o.line), s.agent
             FROM events e
             JOIN occurrences o ON o.event_sequence = e.sequence
             JOIN snapshots s ON s.digest = o.snapshot
             WHERE e.session_id = ?1 AND e.event_id = ?2 AND o.snapshot = ?3
             GROUP BY e.sequence",
            [session, event_id, snapshot],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .optional()?;
    let Some((encoded, line, agent)) = target else {
        let exists: Option<i64> = transaction
            .query_row(
                "SELECT 1 FROM events WHERE session_id = ?1 LIMIT 1",
                [session],
                |row| row.get(0),
            )
            .optional()?;
        if exists.is_none() {
            return Err(format!("no preserved conversation for session {session}").into());
        }
        return Err(
            "The source must identify a preserved user event in the specified snapshot.".into(),
        );
    };
    let original: Event = serde_json::from_str(&encoded)?;
    if !ac_agents::citable(agent.as_deref(), &original) {
        return Err(
            "The source must identify a preserved user event in the specified snapshot.".into(),
        );
    }
    let neighbors = |side: &str, order: &str| -> Result<Vec<Event>> {
        let mut query = transaction.prepare(&format!(
            "SELECT e.event_json, min(o.line) AS line
             FROM events e
             JOIN occurrences o ON o.event_sequence = e.sequence
             WHERE e.session_id = ?1 AND o.snapshot = ?2
             GROUP BY e.sequence
             HAVING line {side} ?3
             ORDER BY line {order}
             LIMIT 2"
        ))?;
        query
            .query_map(params![session, snapshot, line], |row| {
                row.get::<_, String>(0)
            })?
            .map(|encoded| Ok(serde_json::from_str::<Event>(&encoded?)?))
            .collect()
    };
    let mut before = neighbors("<", "DESC")?;
    before.reverse();
    let after = neighbors(">", "ASC")?;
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
    if asked.is_empty() {
        return Ok(HashMap::new());
    }
    let mut connection = open(root)?;
    let db = connection.transaction()?;
    supported(&db)?;
    let mut sequences: Vec<i64> = db
        .prepare("SELECT sequence FROM events WHERE session_id = ?1")?
        .query_map([session], |row| row.get(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    sequences.sort_unstable();
    let mut own =
        db.prepare("SELECT sequence FROM events WHERE session_id = ?1 AND event_id = ?2")?;
    let mut by_seq = db.prepare("SELECT event_json FROM events WHERE sequence = ?1")?;
    let mut replies = HashMap::new();
    for &id in asked {
        let sequence: i64 = own.query_row([session, id], |row| row.get(0))?;
        let Ok(pos) = sequences.binary_search(&sequence) else {
            continue;
        };
        if let Some(reply) = closing(&sequences[pos + 1..], &mut by_seq)? {
            replies.insert(id.to_owned(), reply);
        }
    }
    Ok(replies)
}

fn closing(sequences: &[i64], by_seq: &mut rusqlite::Statement<'_>) -> Result<Option<Reply>> {
    for &sequence in sequences {
        let encoded: String = by_seq.query_row([sequence], |row| row.get(0))?;
        let event: Event = serde_json::from_str(&encoded)?;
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
    let mut events: Vec<(i64, Event)> = transaction
        .prepare("SELECT sequence, event_json FROM events WHERE session_id = ?1 ORDER BY sequence")?
        .query_map([session], |row| {
            Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
        })?
        .map(|row| {
            let (sequence, encoded) = row?;
            Ok((sequence, serde_json::from_str::<Event>(&encoded)?))
        })
        .collect::<Result<Vec<_>>>()?;
    if events.is_empty() {
        return Err(format!("no preserved conversation for session {session}").into());
    }
    events.sort_by_cached_key(|(_, event)| instant(&event.timestamp));
    let total_events = events.len();
    let first_event = if let Some(id) = around {
        let index = events
            .iter()
            .position(|(_, event)| event.id == id)
            .ok_or_else(|| format!("event {id} is not present in session {session}"))?;
        let first = index.saturating_sub(2);
        events.truncate((index + 3).min(total_events));
        events.drain(..first);
        first + 1
    } else {
        1
    };
    let mut sources: HashMap<i64, Vec<Source>> = HashMap::new();
    let mut collect = |mut rows: Rows| -> Result<()> {
        while let Some(row) = rows.next()? {
            sources.entry(row.get(0)?).or_default().push(Source {
                snapshot: row.get(1)?,
                line: row.get(2)?,
                agent: row.get(3)?,
            });
        }
        Ok(())
    };
    if around.is_some() {
        let placeholders = (1..=events.len())
            .map(|i| format!("?{i}"))
            .collect::<Vec<_>>()
            .join(", ");
        let mut query = transaction.prepare(&format!(
            "SELECT o.event_sequence, o.snapshot, o.line, s.agent
             FROM occurrences o
             JOIN snapshots s ON s.digest = o.snapshot
             WHERE o.event_sequence IN ({placeholders})
             ORDER BY o.snapshot, o.line"
        ))?;
        collect(query.query(params_from_iter(events.iter().map(|(seq, _)| *seq)))?)?;
    } else {
        let mut query = transaction.prepare(
            "SELECT o.event_sequence, o.snapshot, o.line, s.agent
             FROM events ev
             JOIN occurrences o ON o.event_sequence = ev.sequence
             JOIN snapshots s ON s.digest = o.snapshot
             WHERE ev.session_id = ?1
             ORDER BY o.snapshot, o.line",
        )?;
        collect(query.query([session])?)?;
    }
    let entries = events
        .into_iter()
        .map(|(sequence, event)| Entry {
            event,
            sources: sources.remove(&sequence).unwrap_or_default(),
        })
        .collect();
    Ok(Conversation {
        session: session.into(),
        total_events,
        first_event,
        entries,
    })
}
