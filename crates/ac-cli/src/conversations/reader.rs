use super::{Conversation, Entry, Event, Result, Source};
use rusqlite::{Connection, OpenFlags, OptionalExtension};
use std::path::Path;

pub(super) fn instant(timestamp: &str) -> Option<time::OffsetDateTime> {
    time::OffsetDateTime::parse(timestamp, &time::format_description::well_known::Rfc3339).ok()
}

pub(crate) fn exact_index(db: &Connection) -> Result<bool> {
    let definition: Option<String> = db
        .query_row(
            "SELECT sql FROM sqlite_schema WHERE type='index' AND name='occurrence_exact_source'",
            [],
            |row| row.get(0),
        )
        .optional()?;
    match definition.as_deref() {
        None => Ok(false),
        Some("CREATE INDEX occurrence_exact_source ON occurrences(event_sequence, snapshot)") => {
            Ok(true)
        }
        Some(_) => Err("Conversation occurrence index has an unexpected definition".into()),
    }
}

pub(crate) fn names_agents(db: &Connection) -> Result<bool> {
    let column = "SELECT count(*) FROM pragma_table_info('snapshots') WHERE name = 'agent'";
    Ok(db.query_row(column, [], |row| row.get(0))?)
}

pub fn history(root: &Path, session: &str, around: Option<&str>) -> Result<Conversation> {
    read_view(root, session, around)
}

fn open(root: &Path) -> Result<Connection> {
    let path = root.join("conversations.sqlite3");
    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY;
    Ok(Connection::open_with_flags(path, flags)?)
}

fn supported(db: &Connection) -> Result<u32> {
    let version: u32 = db.pragma_query_value(None, "user_version", |row| row.get(0))?;
    if !matches!(version, 1 | 2) {
        return Err(format!("unsupported conversation schema version {version}").into());
    }
    Ok(version)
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
    let (log, same) = match names_agents(&db)? {
        true => (
            "agent, original_path",
            "s.agent IS ?2 AND s.original_path IS ?3",
        ),
        false => ("NULL, NULL", "?2 IS ?3"),
    };
    let logs = db
        .prepare(&format!(
            "SELECT DISTINCT {log} FROM snapshots WHERE session_id = ?1"
        ))?
        .query_map([session], |row| Ok((row.get(0)?, row.get(1)?)))?
        .collect::<rusqlite::Result<Vec<Log>>>()?;
    let mut holds = db.prepare(&format!(
        "SELECT 1 FROM occurrences o JOIN snapshots s ON s.digest = o.snapshot
         WHERE o.event_sequence = ?1 AND {same}"
    ))?;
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
    let named = names_agents(&transaction)?;
    let mut entries = Vec::new();
    for row in rows {
        let (sequence, encoded) = row?;
        let event: Event = serde_json::from_str(&encoded)?;
        let mut sources = transaction.prepare(if named {
            "SELECT o.snapshot, o.line, s.agent FROM occurrences o JOIN snapshots s ON s.digest = o.snapshot WHERE o.event_sequence = ?1 ORDER BY o.snapshot, o.line"
        } else {
            "SELECT snapshot, line, NULL FROM occurrences WHERE event_sequence = ?1 ORDER BY snapshot, line"
        })?;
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
