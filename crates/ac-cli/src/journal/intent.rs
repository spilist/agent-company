use super::{Result, Source};
use crate::{
    conversations::{self, Event},
    storage,
};
use std::path::Path;

type Context = (Event, Vec<Event>, Vec<Event>);

/// A workspace source names one text: a message as first sent, or one amendment of a message.
const NATIVE: &str = "SELECT id,source,digest FROM workspace_comments UNION ALL SELECT id,source,digest FROM workspace_amendments";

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
