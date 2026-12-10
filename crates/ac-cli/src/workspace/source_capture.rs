//! Expose delegated-open capture status without distributing scoped source bytes.
use super::Result;
use rusqlite::OptionalExtension;
use serde_json::{Value, json};

/// A failed open-time association retains its specific capacity or receipt reason.
pub(super) fn missing_reason(db: &rusqlite::Connection, task: &str) -> Result<Option<String>> {
    let Some(key) = task
        .strip_prefix("ws-")
        .and_then(|s| s.strip_suffix("-task"))
    else {
        return Ok(None);
    };
    Ok(db.query_row("SELECT json_extract(receipt,'$.source_context.reason') FROM workspace_requests WHERE key=?1 AND json_extract(request,'$.command.operation')='open'",[key],|r|r.get::<_,Option<String>>(0)).optional()?.flatten())
}

/// Expose only associations for task threads visible in the caller's workspace projection.
pub fn project(
    db: &rusqlite::Connection,
    threads: &[super::types::Thread],
    viewer: Option<&str>,
) -> Result<Vec<Value>> {
    let mut result = Vec::new();
    let full_access = super::generated::tool_source_full_access(
        viewer == Some("commander"),
        viewer.is_some() && super::lifecycle::main_session(db)?.as_deref() == viewer,
    );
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
                let scoped_state = if !full_access && state == "ready" {
                    "partial"
                } else {
                    state.as_str()
                };
                json!({"state":scoped_state,"head":head,"reason":reason,"earlier_access_incomplete":!full_access})
            } else {
                json!({"state":"unknown", "reason":missing_reason(db,id)?.unwrap_or_else(|| "This work has no verified terminal source context".into())})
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
