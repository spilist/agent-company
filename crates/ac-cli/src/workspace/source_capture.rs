//! Delegated opens have no proven terminal source association.
use super::Result;
use serde_json::{Value, json};

/// Expose only associations for task threads visible in the caller's workspace projection.
pub fn project(db: &rusqlite::Connection, threads: &[super::types::Thread]) -> Result<Vec<Value>> {
    let mut result = Vec::new();
    for thread in threads {
        let super::types::Target::Task { id } = &thread.target else {
            continue;
        };
        let Some(key) = id.strip_prefix("ws-").and_then(|s| s.strip_suffix("-task")) else {
            continue;
        };
        let found: bool = db.query_row(
            "SELECT EXISTS(SELECT 1 FROM workspace_requests WHERE key=?1 AND json_extract(request,'$.command.operation')='open')",
            [key], |r| r.get(0),
        )?;
        if found {
            let mut source = json!({"state":"unknown", "reason":"This work has no verified terminal source context"});
            source["task"] = json!(id);
            source["thread"] = json!(thread.id);
            result.push(source);
        }
    }
    Ok(result)
}
