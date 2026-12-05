use super::{Result, Source};
use crate::{
    conversations::{self, Event},
    storage,
};
use std::{fs, path::Path};

type Context = (Event, Vec<Event>, Vec<Event>);

pub fn preserved(db: &rusqlite::Connection, root: &Path, source: &Source) -> Result<Context> {
    if source.snapshot.len() != 64 || !source.snapshot.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("Source snapshot must be its SHA-256 digest".into());
    }
    if source.session == "ac.workspace" {
        let (encoded, digest): (String, String) = db.query_row(
            "SELECT source, digest FROM workspace_comments WHERE id = ?1",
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
    let bytes = fs::read(
        root.join("sources")
            .join(format!("{}.jsonl", source.snapshot)),
    )?;
    if storage::digest(&bytes) != source.snapshot {
        return Err(
            "Preserved source snapshot is damaged; restore it before adopting intent.".into(),
        );
    }
    let mut events: Vec<_> = conversations::history(root, &source.session, None)?
        .entries
        .into_iter()
        .filter_map(|entry| {
            entry
                .sources
                .iter()
                .find(|s| s.snapshot == source.snapshot)
                .map(|s| s.line)
                .map(|line| (line, entry.event))
        })
        .collect();
    events.sort_by_key(|(line, _)| *line);
    let index = events
        .iter()
        .position(|(_, event)| event.id == source.event && event.role == "user")
        .ok_or("The source must identify a preserved user event in the specified snapshot.")?;
    events.truncate(index + 3);
    let after = events
        .split_off(index + 1)
        .into_iter()
        .map(|(_, event)| event)
        .collect();
    let original = events.pop().ok_or("Preserved source disappeared")?.1;
    let before = events
        .into_iter()
        .skip(index.saturating_sub(2))
        .map(|(_, event)| event)
        .collect();
    Ok((original, before, after))
}
