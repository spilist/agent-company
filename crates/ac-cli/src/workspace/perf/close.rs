//! A recovered incident closes itself once its recovery sample is on the conversation.
use crate::{
    journal::{self, generated::Phase},
    workspace::{client, threads},
};
use serde_json::{Value, json};

/// Say the incident recovered by cancelling it, with a fixed key so a retry replays.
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

/// The cancel request for an incident still open, or none when someone already settled it.
pub(super) fn cancel(
    db: &rusqlite::Connection,
    task: &str,
    evidence: &str,
) -> super::Result<Option<Value>> {
    let current: journal::types::Task =
        journal::store::load(db, "SELECT document FROM tasks WHERE id=?1", task)?;
    if !matches!(
        current.state.phase,
        Phase::Ready | Phase::Running | Phase::Waiting | Phase::Reported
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
