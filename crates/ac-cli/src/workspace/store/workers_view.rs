use super::{Result, Value, json, standing, storage};
use crate::workspace::{board, conversation, threads};
use std::path::Path;

pub(in crate::workspace) fn workers_view(root: &Path, viewer: &str) -> Result<Value> {
    let mut db = storage::read_database(&root.join("journal.sqlite3"))?;
    let tx = db.transaction()?;
    super::schema(&tx)?;
    let threads = threads::all(&tx)?;
    let questions = conversation::questions(&tx, &threads, Some(viewer))?;
    let journal = super::history::journal_current(&tx, root)?;
    let mut conditions = standing(&tx, root)?;
    crate::workspace::duty::attach(&tx, &mut conditions)?;
    board::order(&mut conditions);
    Ok(json!({
        "view": "workers",
        "schema": "ac.workspace.v3",
        "actor": viewer,
        "journal": {"tasks": journal.tasks, "missions": journal.missions},
        "sessions": super::sessions(&tx)?,
        "grants": crate::workspace::authority::grants(&tx)?,
        "threads": threads,
        "questions": questions,
        "conditions": conditions,
        "seat": {"automatic_queue": crate::workspace::landing::serial::enabled()},
        "own_report_sequence": crate::workspace::readings::report_sequence(&tx, viewer)?,
    }))
}
