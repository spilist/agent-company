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
    conversations::preserved(root, &source.session, &source.event, &source.snapshot)
}
