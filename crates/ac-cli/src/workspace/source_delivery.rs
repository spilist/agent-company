//! Minimal task source delivery: nearest verified input only.
//! Fail-open: unknown when no claim, no verified input, or transcript unreadable.
//! No older substitution: if nearest is unverified, result is unknown, not older.
//! No later leak: only ancestors of the tool invocation are read.
//! No report fences: never blocks reporting.

use super::{Result, generated};
use crate::storage;
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::json;
use std::path::Path;

/// Return nearest verified human input for a task, or unknown.
/// `root` is workspace store dir holding journal.sqlite3.
pub fn nearest(root: &Path, actor: &str, task: &str) -> Result<serde_json::Value> {
    let db = storage::read_database(&root.join("journal.sqlite3"))?;
    let authorized = is_participant(&db, actor, task)?;
    if !authorized {
        return Ok(json!({"task": task, "state": "unknown", "reason": "No claim or no access"}));
    }
    let claim: Option<(String, String, String, String)> = db
        .query_row(
            "SELECT provider_session,tool_id,transcript,command_digest FROM workspace_tool_claims WHERE task=?1",
            [task],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .optional()?;
    let Some((session, tool, transcript, _digest)) = claim else {
        return Ok(
            json!({"task": task, "state": "unknown", "reason": "No tool receipt was associated with this work"}),
        );
    };
    // Fail-open: transcript unreadable -> unknown
    let snapshot = match ac_agents::claude_lineage::snapshot(Path::new(&transcript)) {
        Ok(s) => s,
        Err(_) => {
            return Ok(
                json!({"task": task, "state": "unknown", "reason": "Transcript capture could not be verified"}),
            );
        }
    };
    let sources = match ac_agents::claude_lineage::sources(&snapshot.records, &session, &tool) {
        Ok(v) => v,
        Err(_) => {
            return Ok(
                json!({"task": task, "state": "unknown", "reason": "Lineage ambiguous or incomplete"}),
            );
        }
    };
    // Nearest only: the last ancestor is the candidate; if it is not citable,
    // the answer is unknown. Never substitute an older input.
    // Engine comes from the claim's actor (the opener), which holds the
    // provider session that the transcript belongs to.
    let claim_actor: String = db
        .query_row(
            "SELECT actor FROM workspace_tool_claims WHERE task=?1",
            [task],
            |r| r.get(0),
        )
        .optional()?
        .unwrap_or_else(|| actor.to_owned());
    let engine: Option<String> = db
        .query_row(
            "SELECT json_extract(document,'$.engine') FROM workspace_sessions WHERE id=?1",
            [&claim_actor],
            |r| r.get(0),
        )
        .optional()?
        .flatten();
    let candidate = sources.last();
    let nearest = candidate.filter(|e| ac_agents::citable(engine.as_deref(), e));
    match nearest {
        Some(ev) => Ok(json!({
            "task": task,
            "state": "ready",
            "nearest_verified_input": {"session": session, "event": ev.id},
            "event": {"id": ev.id, "kind": ev.kind, "content": ev.content},
            "scope": "Only the nearest input before the tool invocation is returned."
        })),
        None => Ok(
            json!({"task": task, "state": "unknown", "reason": "No verified human input before the tool invocation", "nearest_verified_input": null}),
        ),
    }
}

fn is_participant(db: &Connection, actor: &str, task: &str) -> Result<bool> {
    let (assignee, consumer): (bool, bool) = db
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM workspace_threads WHERE json_extract(target,'$.kind')='task' AND json_extract(target,'$.id')=?1 AND session=?2), \
             EXISTS(SELECT 1 FROM tasks t WHERE t.id=?1 AND json_extract(t.document,'$.revisions[#-1].consumer')=?2)",
            params![task, actor],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
    let commander = actor == "commander";
    let main = super::lifecycle::main_session(db)?.as_deref() == Some(actor);
    let _full = generated::tool_source_full_access(commander, main);
    Ok(generated::tool_source_access(
        commander, main, assignee, consumer,
    ))
}

/// Paged read for server endpoint; single page with nearest only.
pub fn page(root: &Path, actor: &str, task: &str) -> Result<serde_json::Value> {
    nearest(root, actor, task)
}
