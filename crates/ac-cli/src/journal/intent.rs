use super::{Result, Source};
use crate::{
    conversations::{self, Event},
    storage,
};
use std::path::Path;

type Context = (Event, Vec<Event>, Vec<Event>);

/// A workspace source names one text: a message as first sent, or one amendment of a message.
const NATIVE: &str = "SELECT id,source,digest FROM workspace_comments UNION ALL SELECT id,source,digest FROM workspace_amendments";

// The attestation path must not materialize an entire conversation under the writer lock.
// Larger snapshots are explicitly unavailable until a separately qualified streaming path exists.
pub fn bounded_event(db: &rusqlite::Connection, root: &Path, source: &Source) -> Result<Event> {
    verified_event(db, root, source, Some(8 * 1024 * 1024))
}

pub fn streaming_event(db: &rusqlite::Connection, root: &Path, source: &Source) -> Result<Event> {
    verified_event(db, root, source, None)
}

fn verified_event(
    db: &rusqlite::Connection,
    root: &Path,
    source: &Source,
    limit: Option<u64>,
) -> Result<Event> {
    const EVENT_LIMIT: i64 = 1024 * 1024;
    if source.snapshot.len() != 64 || !source.snapshot.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("Source snapshot must be its SHA-256 digest".into());
    }
    let (event, agent): (Event, Option<String>) = if source.session == "ac.workspace" {
        let (encoded, digest): (Option<String>, String) = db.query_row(
            &format!("SELECT CASE WHEN octet_length(source) <= ?2 THEN source END, digest FROM ({NATIVE}) WHERE id = ?1"),
            rusqlite::params![source.event, EVENT_LIMIT], |row| Ok((row.get(0)?, row.get(1)?)))?;
        let encoded = encoded.ok_or("Source event exceeds the attestation limit")?;
        if digest != source.snapshot || storage::digest(encoded.as_bytes()) != digest {
            return Err("Native request source must match its preserved digest".into());
        }
        (serde_json::from_str(&encoded)?, None)
    } else {
        let mut archive = storage::read_database(&root.join("conversations.sqlite3"))?;
        let transaction = archive.transaction()?;
        let version: u32 =
            transaction.pragma_query_value(None, "user_version", |row| row.get(0))?;
        if !matches!(version, 1 | 2) {
            return Err("Unsupported conversation schema".into());
        }
        let sequence: i64 = transaction.query_row(
            "SELECT sequence FROM events WHERE session_id=?1 AND event_id=?2",
            rusqlite::params![source.session, source.event],
            |row| row.get(0),
        )?;
        let line: i64 = if conversations::exact_index(&transaction)? {
            transaction.query_row(
                "SELECT line FROM occurrences INDEXED BY occurrence_exact_source WHERE event_sequence=?1 AND snapshot=?2 LIMIT 1",
                rusqlite::params![sequence,source.snapshot], |row| row.get(0))?
        } else {
            let mut query = transaction.prepare("SELECT CASE WHEN octet_length(snapshot)=64 THEN snapshot END, line FROM occurrences INDEXED BY event_sources WHERE event_sequence=?1 LIMIT 33")?;
            let matches = query
                .query_map([sequence], |row| {
                    Ok((row.get::<_, Option<String>>(0)?, row.get::<_, i64>(1)?))
                })?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            matches.into_iter().find(|(snapshot,_)| snapshot.as_deref() == Some(&source.snapshot))
                .map(|(_,line)| line).ok_or("Snapshot occurrence not found within the bounded lookup; source membership is unknown")?
        };
        let encoded: Option<String> = transaction.query_row("SELECT CASE WHEN octet_length(event_json) <= ?2 THEN event_json END FROM events WHERE sequence=?1",
            rusqlite::params![sequence,EVENT_LIMIT], |row| row.get(0))?;
        let indexed: Event =
            serde_json::from_str(&encoded.ok_or("Source event exceeds the attestation limit")?)?;
        let agent = conversations::snapshot_agent(&transaction, &source.snapshot)?;
        drop(transaction);
        drop(archive);
        let (snapshot, session) = (&source.snapshot, &source.session);
        let original =
            super::source_record::verify(root, snapshot, session, line, limit, agent.as_deref())?;
        if original != indexed {
            return Err("Indexed event does not match its preserved source record".into());
        }
        (original, agent)
    };
    let native = source.session == "ac.workspace" && event.role == "user";
    let citable = conversations::citable(agent.as_deref(), &event);
    if !(native || citable) || event.id != source.event {
        return Err("Source must identify a preserved user-role event".into());
    }
    Ok(event)
}

pub fn preserved(db: &rusqlite::Connection, root: &Path, source: &Source) -> Result<Context> {
    if source.snapshot.len() != 64 || !source.snapshot.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("Source snapshot must be its SHA-256 digest".into());
    }
    if source.session == "ac.workspace" {
        let (encoded, digest): (String, String) = db.query_row(
            &format!("SELECT source, digest FROM ({NATIVE}) WHERE id = ?1"),
            [&source.event],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )?;
        if digest != source.snapshot || storage::digest(encoded.as_bytes()) != digest {
            return Err("Native request source must match its preserved digest".into());
        }
        let event: Event = serde_json::from_str(&encoded)?;
        if event.role != "user" {
            return Err("Mission intent must refer to a user request".into());
        }
        return Ok((event, vec![], vec![]));
    }
    conversations::open_snapshot(root, &source.snapshot)
        .and_then(|stored| stored.verify(|_| Ok(())))
        .map_err(|error| {
            format!(
                "Preserved source snapshot is damaged ({error}); restore it before adopting intent."
            )
        })?;
    let mut events: Vec<_> = conversations::history(root, &source.session, None)?
        .entries
        .into_iter()
        .filter_map(|entry| {
            let cited = |s: conversations::Source| (s.snapshot == source.snapshot).then_some(s);
            let cited = entry.sources.into_iter().find_map(cited)?;
            Some((cited.line, cited.agent, entry.event))
        })
        .collect();
    events.sort_by_key(|(line, ..)| *line);
    let index = events
        .iter()
        .position(|(_, agent, event)| {
            event.id == source.event && conversations::citable(agent.as_deref(), event)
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
