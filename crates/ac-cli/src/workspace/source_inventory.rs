pub(crate) mod generated;

use super::Result;
use crate::storage;
use serde_json::{Value, json};
use std::path::Path;

pub(crate) fn attribute_all(rows: &[generated::Row]) -> Vec<generated::Sender> {
    let mut seen = Vec::new();
    rows.iter()
        .map(|row| {
            let sender = generated::row_sender(&seen, row);
            seen.extend(generated::row_counted(row));
            sender
        })
        .collect()
}

pub fn source_digest(root: &Path, session: &str, event: &str, snapshot: &str) -> Result<Value> {
    let db = storage::read_database(&root.join("journal.sqlite3"))?;
    let source = crate::journal::Source {
        session: session.into(),
        event: event.into(),
        snapshot: snapshot.into(),
    };
    let event = crate::journal::intent::streaming_event(&db, root, &source)?;
    Ok(
        json!({"source":source,"content_digest":storage::digest(&serde_json::to_vec(&event.content)?),
        "selection":"unknown","human_origin":"unknown","authority":"not evaluated"}),
    )
}
