//! Whether an incident origin names a task and its own conversation.
use crate::{storage, workspace::types::Target};
use rusqlite::OptionalExtension;
use std::path::Path;

// Missing records and mismatched targets are configuration errors. A failed
// database read is different: leave outstanding work intact and retry later.
pub(super) fn valid_origin(db: &rusqlite::Connection, origin: &str) -> super::Result<bool> {
    let task: bool = db.query_row(
        "SELECT EXISTS(SELECT 1 FROM tasks WHERE id=?1)",
        [origin],
        |r| r.get(0),
    )?;
    let target: Option<String> = db
        .query_row(
            "SELECT target FROM workspace_threads WHERE id=?1",
            [origin],
            |r| r.get(0),
        )
        .optional()?;
    let Some(target) = target else {
        return Ok(false);
    };
    let target: Target = serde_json::from_str(&target)?;
    Ok(task
        && target
            == Target::Task {
                id: origin.to_owned(),
            })
}

pub(super) fn validate_origin(root: &Path, origin: &str) -> super::Result<bool> {
    let db = storage::read_database(&root.join("journal.sqlite3"))?;
    valid_origin(&db, origin)
}
