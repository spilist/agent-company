//! Inputs to review and installation decisions.
use super::Result;
use crate::{
    storage,
    workspace::{conversation, lifecycle, store, threads},
};
use rusqlite::Connection;
use serde_json::Value;
use std::path::Path;

// Reuse the selecting transaction when present; merge and install checks open a fresh
// snapshot. Inside the tick it also sees the tick's own uncommitted landing rows, which
// no decision input reads.
pub(super) fn decision_view(root: &Path, actor: &str) -> Result<Value> {
    let mut db = storage::read_database(&root.join("journal.sqlite3"))?;
    let tx = db.transaction()?;
    in_transaction(&tx, root, actor)
}

fn main_state(db: &Connection) -> Result<(u64, Value)> {
    let (age, decisions): (i64, String) = db.query_row(
        "SELECT (SELECT unixepoch('now')-COALESCE(unixepoch((SELECT json_extract(receipt,'$.recorded_at') FROM workspace_requests r WHERE ((json_extract(r.request,'$.actor')=?1 AND COALESCE(json_extract(r.receipt,'$.origin'),'')<>'landing') OR (json_extract(r.request,'$.acting')=?1 AND COALESCE(json_extract(r.receipt,'$.origin'),'')<>'landing') OR (json_extract(r.request,'$.command.operation')='bind' AND json_extract(r.request,'$.command.session')=?1)) ORDER BY unixepoch(json_extract(r.receipt,'$.recorded_at')) DESC, r.rowid DESC LIMIT 1)),unixepoch('now'))), COALESCE((SELECT json_group_array(json_array(c.thread,c.report)) FROM workspace_comments c WHERE json_extract(c.source,'$.kind')='landing_review' AND json_extract(c.source,'$.record.main')=1 AND NOT EXISTS(SELECT 1 FROM workspace_requests r WHERE r.key=c.id AND json_extract(r.receipt,'$.origin')='landing')),'[]')",
        [&lifecycle::main_session(db)?],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    let quiet = u64::try_from(age.max(0))?.saturating_mul(1000);
    Ok((quiet, serde_json::from_str(&decisions)?))
}

pub(super) fn in_transaction(db: &Connection, root: &Path, actor: &str) -> Result<Value> {
    store::schema(db)?;
    let (main_quiet_ms, main_decisions) = main_state(db)?;
    let mut threads = threads::all(db)?;
    // A question in another conversation can still hold this report. Answers,
    // later commander comments and review records are read on the task itself.
    let questions = conversation::questions(db, &threads, Some(actor))?;
    let journal = store::read_journal(db, root)?;
    // Every task stays, so an ineligible one is held with its own reason.
    threads.retain(|thread| journal.tasks.iter().any(|t| t.id == thread.id));
    let reported: Vec<_> = threads
        .iter()
        .filter(|thread| {
            journal.tasks.iter().any(|t| {
                t.id == thread.id && t.state.phase == crate::journal::generated::Phase::Reported
            })
        })
        .cloned()
        .collect();
    Ok(serde_json::json!({
        "actor": actor,
        "main_brief": {"main_session": lifecycle::main_session(db)?},
        "journal": {"tasks": journal.tasks, "missions": journal.missions},
        "threads": threads, "questions": questions,
        "comments": store::read_comments(db, &reported)?,
        "main_quiet_ms": main_quiet_ms,
        "main_decisions": main_decisions,
    }))
}
