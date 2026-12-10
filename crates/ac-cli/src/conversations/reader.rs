use super::{Conversation, Entry, Event, Result, Source};
use rusqlite::{Connection, OpenFlags, OptionalExtension};
use std::{collections::HashSet, path::Path};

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

pub(crate) fn snapshot_agent(db: &Connection, digest: &str) -> Result<Option<String>> {
    if !names_agents(db)? {
        return Ok(None);
    }
    let recorded = "SELECT agent FROM snapshots WHERE digest = ?1";
    Ok(db.query_row(recorded, [digest], |row| row.get(0))?)
}

pub fn read(root: &Path, session: &str, around: Option<&str>) -> Result<Conversation> {
    read_view(root, session, around, false)
}

pub fn history(root: &Path, session: &str, around: Option<&str>) -> Result<Conversation> {
    read_view(root, session, around, true)
}

fn read_view(
    root: &Path,
    session: &str,
    around: Option<&str>,
    archive: bool,
) -> Result<Conversation> {
    let mut connection = Connection::open_with_flags(
        root.join("conversations.sqlite3"),
        OpenFlags::SQLITE_OPEN_READ_ONLY,
    )?;
    let transaction = connection.transaction()?;
    read_view_in(&transaction, session, around, archive)
}

/// Caller may hold a read transaction across an admission check and this projection.
pub(crate) fn history_in(db: &Connection, session: &str) -> Result<Conversation> {
    read_view_in(db, session, None, true)
}

fn read_view_in(
    transaction: &Connection,
    session: &str,
    around: Option<&str>,
    archive: bool,
) -> Result<Conversation> {
    let version: u32 = transaction.pragma_query_value(None, "user_version", |row| row.get(0))?;
    if !matches!(version, 1 | 2) {
        return Err(format!("unsupported conversation schema version {version}").into());
    }
    let head: Option<String> = if version == 2 {
        transaction
            .query_row(
                "SELECT snapshot FROM conversation_heads WHERE session_id = ?1",
                [session],
                |row| row.get(0),
            )
            .optional()?
    } else {
        None
    };
    let selected: HashSet<i64> = if head.is_some() {
        transaction
            .prepare("SELECT event_sequence FROM conversation_selection WHERE session_id = ?1")?
            .query_map([session], |row| row.get(0))?
            .collect::<rusqlite::Result<_>>()?
    } else {
        HashSet::new()
    };
    let use_selection = head.is_some() && !archive;
    let mut query = transaction.prepare(if use_selection {
        "SELECT e.sequence, e.event_json FROM conversation_selection s
         JOIN events e ON e.sequence = s.event_sequence WHERE s.session_id = ?1 ORDER BY s.position"
    } else {
        "SELECT sequence, event_json FROM events WHERE session_id = ?1 ORDER BY timestamp, sequence"
    })?;
    let rows = query.query_map([session], |row| {
        Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
    })?;
    let named = names_agents(transaction)?;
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
        entries.push(Entry {
            event,
            sources,
            selected: head.as_ref().map(|_| selected.contains(&sequence)),
        });
    }
    if entries.is_empty() && head.is_none() {
        return Err(format!("no preserved conversation for session {session}").into());
    }
    let total_events = entries.len();
    let first_event = if let Some(id) = around {
        let index = entries.iter().position(|entry| entry.event.id == id)
            .ok_or_else(|| if use_selection {
                format!("event {id} is not in the selected conversation; use conversations history to inspect preserved versions")
            } else {
                format!("event {id} is not present in session {session}")
            })?;
        let first = index.saturating_sub(2);
        entries.truncate((index + 3).min(total_events));
        entries.drain(..first);
        first + 1
    } else {
        1
    };
    Ok(Conversation {
        session: session.into(),
        head,
        view: if use_selection { "selected" } else { "archive" },
        total_events,
        first_event,
        entries,
    })
}

#[cfg(test)]
mod transaction_tests {
    use super::*;
    use rusqlite::params;
    use serde_json::json;

    #[test]
    fn admission_and_history_share_one_snapshot_during_import() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("archive.db");
        let mut read = Connection::open(&path).unwrap();
        read.execute_batch("PRAGMA journal_mode=WAL; CREATE TABLE events(sequence INTEGER PRIMARY KEY, session_id TEXT, event_id TEXT, timestamp TEXT, event_json TEXT); CREATE TABLE occurrences(snapshot TEXT,line INTEGER,event_sequence INTEGER); CREATE TABLE snapshots(digest TEXT); PRAGMA user_version=1;").unwrap();
        let event = |id: &str| {
            json!({"id":id,"timestamp":"2026-01-01","kind":"message","role":"user","origin":"user","content":[],"record":{}}).to_string()
        };
        read.execute(
            "INSERT INTO events(session_id,event_id,timestamp,event_json) VALUES('s','one','1',?1)",
            params![event("one")],
        )
        .unwrap();
        let tx = read.transaction().unwrap();
        let count: i64 = tx
            .query_row(
                "SELECT count(*) FROM events WHERE session_id='s'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(count, 1);
        let writer = Connection::open(&path).unwrap();
        writer.execute("INSERT INTO events(session_id,event_id,timestamp,event_json) VALUES('s','two','2',?1)", params![event("two")]).unwrap();
        assert_eq!(history_in(&tx, "s").unwrap().entries.len(), 1);
        drop(tx);
        assert_eq!(history_in(&read, "s").unwrap().entries.len(), 2);
    }
}
