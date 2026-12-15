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

/// The external review verdict reads only the task's own conversation.
pub(super) fn task_comments(root: &Path, task: &str) -> Result<Value> {
    let mut db = storage::read_database(&root.join("journal.sqlite3"))?;
    let tx = db.transaction()?;
    store::schema(&tx)?;
    Ok(serde_json::json!({"comments": store::comments_for(&tx, &[task])?}))
}

pub(super) fn in_transaction(db: &Connection, root: &Path, actor: &str) -> Result<Value> {
    store::schema(db)?;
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
    }))
}
