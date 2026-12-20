//! Registration, supervision and cleanup need current authority across all tasks and routes.
//! A task-only read could hide a sibling route or a grant held for other work.
use super::{
    Path, Result, SCHEMA, Value, authority, conversation, history, ordered_conditions, read,
    readings, sessions, standing, threads,
};
use serde_json::json;

pub(in crate::workspace) fn workers_view(root: &Path, viewer: &str) -> Result<Value> {
    read(root, |tx| {
        let conditions = ordered_conditions(tx, standing(tx, root)?)?;
        let journal = history::look_journal(tx, root)?;
        let threads = threads::all(tx)?;
        let questions = conversation::questions(tx, &threads, Some(viewer))?;
        Ok(json!({
            "view": "workers",
            "schema": SCHEMA,
            "actor": viewer,
            "journal": {"tasks": journal.tasks, "missions": journal.missions},
            "sessions": sessions(tx)?,
            "grants": authority::grants(tx)?,
            "threads": threads,
            "questions": questions,
            "conditions": conditions,
            "own_report_sequence": readings::report_sequence(tx, viewer)?,
        }))
    })
}
