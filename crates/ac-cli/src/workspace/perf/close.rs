use crate::{
    journal::{self, generated::Phase},
    workspace::{client, threads},
};
use serde_json::{Value, json};

pub(super) fn finish(
    db: &rusqlite::Connection,
    endpoint: &str,
    credential: &std::path::Path,
    task: &str,
    sample: &str,
    evidence: &str,
) -> super::Result<()> {
    if let Some(command) = cancel(db, task, evidence)? {
        client::session_call(
            endpoint,
            credential,
            "commands",
            Some(&json!({"key":format!("perf-close-{sample}"),"command":command})),
        )?;
    }
    Ok(())
}

pub(super) fn cancel(
    db: &rusqlite::Connection,
    task: &str,
    evidence: &str,
) -> super::Result<Option<Value>> {
    let current: journal::types::Task =
        journal::store::load(db, "SELECT document FROM tasks WHERE id=?1", task)?;
    if !matches!(
        current.state.phase,
        Phase::Ready | Phase::Running | Phase::Waiting
    ) {
        return Ok(None);
    }
    let expected = threads::basis(db, task)?
        .task
        .ok_or("Incident conversation must belong to a task")?
        .expected;
    Ok(Some(
        json!({"operation":"cancel","task":task,"expected":expected,
        "reason":format!("Recovered below 1.5x its baseline; no further action needed. {evidence}")}),
    ))
}

pub(super) fn settled(db: &rusqlite::Connection, task: &str, sample: &str) -> super::Result<bool> {
    let query = |sql: &str, key: String| db.query_row(sql, [key], |r| r.get::<_, bool>(0));
    Ok(query(
        "SELECT EXISTS(SELECT 1 FROM workspace_requests WHERE key=?1)",
        format!("perf-close-{sample}"),
    )? || !query(
        "SELECT EXISTS(SELECT 1 FROM tasks WHERE id=?1)",
        task.to_owned(),
    )? || cancel(db, task, "")?.is_none())
}
