use super::{Result, landing, types::Command};
use crate::journal::GateStatus;
use rusqlite::Connection;
use serde_json::{Value, json};

pub(super) const OUTSIDE: &str = "ac:outside-queue";

pub(super) fn automatic(view: &Value, slug: &str) -> bool {
    slug == "ac"
        && view["seat"]["automatic_queue"]
            .as_bool()
            .unwrap_or_else(landing::serial::enabled)
}

fn repository(db: &Connection, task: &str) -> Option<String> {
    let raw: String = db
        .query_row("SELECT document FROM tasks WHERE id=?1", [task], |r| {
            r.get(0)
        })
        .ok()?;
    landing::supervisor::task_repository(db, &serde_json::from_str(&raw).ok()?).ok()
}

pub(super) fn attach(db: &Connection, command: &Command, result: &mut Value) -> Result<()> {
    if let Some(handoff) = check(db, command)? {
        result["handoff"] = handoff;
    }
    Ok(())
}

fn check(db: &Connection, command: &Command) -> Result<Option<Value>> {
    let Command::Report {
        task,
        commit,
        gate,
        evidence,
        ..
    } = command
    else {
        return Ok(None);
    };
    let queued = evidence.iter().any(|e| e.reference == "ac:queue");
    let unpassed = match (gate, commit) {
        (_, None) => Some("no commit"),
        (None, _) => Some("gate not supplied"),
        (Some(g), _) if g.status == GateStatus::Fail => Some("gate failed"),
        (Some(g), _) if g.status == GateStatus::NotRun => Some("gate not run"),
        (Some(g), Some(c)) if g.observation.trim().is_empty() || !landing::oid(c) => {
            Some("gate or commit incomplete")
        }
        _ => None,
    };
    if unpassed.is_some() && !queued {
        return Ok(None);
    }
    let not = |reason: &str| Ok(Some(json!({"status":"not_applicable","reason":reason})));
    if !landing::serial::enabled() {
        return not("the automatic queue is not enabled");
    }
    match repository(db, task).as_deref() {
        Some("ac") => (),
        Some(_) => return not("the automatic queue serves only the ac repository"),
        None => return not("the task repository is unknown"),
    }
    if let Some(reason) = unpassed {
        return Ok(Some(json!({"status":"not_queued","reason":reason})));
    }
    let mode = landing::serial::queue_mode(
        evidence
            .iter()
            .map(|e| (Some(e.reference.as_str()), Some(e.observation.as_str()))),
    );
    let declared: Vec<&str> = evidence
        .iter()
        .filter(|e| e.reference == OUTSIDE)
        .map(|e| e.observation.trim())
        .collect();
    if declared.is_empty() && landing::generated::serial_entry(true, mode.is_some(), &mode) {
        return Ok(Some(json!({"status":"handoff_recorded","mode":mode})));
    }
    if let [reason] = declared[..]
        && !queued
        && !reason.is_empty()
    {
        return Ok(Some(json!({"status":"outside_queue","reason":reason})));
    }
    let problem = match (queued, declared.len()) {
        (true, 0) => "duplicate or invalid ac:queue",
        (false, 0) => "neither ac:queue nor ac:outside-queue",
        (true, _) => "both ac:queue and ac:outside-queue",
        _ => "ac:outside-queue needs exactly one row with a reason",
    };
    Err(format!("Report not sent ({problem}). The take stays open; correct the evidence and resend with the same key. Choose one: for private, manual, unfinished or unauthorized work, or when unsure about publication, add one row {{\"reference\":\"{OUTSIDE}\",\"observation\":\"<why>\"}}; only for verified public work authorized for the automatic queue, add exactly one row {{\"reference\":\"ac:queue\",\"observation\":\"decision\"}} (\"routine\" only under docs/Landing.md). Never add ac:queue or publish just to clear this check.").into())
}
