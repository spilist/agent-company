use super::{
    Path, Result, SCHEMA, Value, authority, history, ordered_conditions, read, readings, sessions,
    standing, threads,
};
use serde_json::json;

pub(in crate::workspace) fn workers_view(root: &Path, viewer: &str) -> Result<Value> {
    read(root, |tx| {
        let conditions = ordered_conditions(tx, standing(tx, root)?)?;
        let journal = history::look_journal(tx, root)?;
        let threads = threads::all(tx)?;
        Ok(json!({
            "view": "workers",
            "schema": SCHEMA,
            "actor": viewer,
            "journal": {"tasks": journal.tasks, "missions": journal.missions},
            "sessions": sessions(tx)?,
            "grants": authority::grants(tx)?,
            "threads": threads,
            "conditions": conditions,
            "own_report_sequence": readings::report_sequence(tx, viewer)?,
        }))
    })
}
