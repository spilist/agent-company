//! Expose delegated-open capture status without distributing scoped source bytes.
use super::Result;
use rusqlite::OptionalExtension;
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
        let actor: Option<String> = db.query_row(
            "SELECT json_extract(request,'$.actor') FROM workspace_requests WHERE key=?1 AND json_extract(request,'$.command.operation')='open'",
            [key], |r| r.get(0),
        ).optional()?;
        if let Some(actor) = actor {
            let claim: Option<(String, Option<String>, Option<String>)> = db
                .query_row(
                    "SELECT state,head_digest,reason FROM workspace_tool_claims WHERE task=?1",
                    [id],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                )
                .optional()?;
            let mut source = if let Some((state, head, reason)) = claim {
                json!({"state":state,"head":head,"reason":reason})
            } else {
                json!({"state":"unknown", "reason":"This work has no verified terminal source context"})
            };
            source["task"] = json!(id);
            source["thread"] = json!(thread.id);
            source["mission_source_role"] = json!(if actor == "commander" {
                "open_message"
            } else {
                "delegation_authority_or_unknown"
            });
            source["request_identification"] = json!("unknown");
            result.push(source);
        }
    }
    Ok(result)
}
