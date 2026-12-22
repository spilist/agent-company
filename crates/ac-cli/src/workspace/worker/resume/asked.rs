use super::{Result, repair_key};
use crate::journal::{prerequisites, types::Task};
use rusqlite::{OptionalExtension, params};
use serde_json::Value;

/// Requests share one sequence, unlike timestamps, even when both arrive in the same millisecond.
fn newer(
    db: &rusqlite::Connection,
    task: &str,
    report: &str,
    main: &str,
    repair: bool,
) -> Result<Option<String>> {
    let Some(key) = report.strip_prefix("ws-") else {
        return Ok(None);
    };
    let operation = if repair { "report" } else { "wait" };
    let sequence: Option<i64> = db.query_row("SELECT sequence FROM workspace_requests WHERE key=?1 AND json_extract(request,'$.command.operation')=?2", params![key,operation], |r| r.get(0)).optional()?;
    let Some(sequence) = sequence else {
        return Ok(None);
    };
    let required = repair.then(|| repair_key(task, report));
    Ok(db.query_row("SELECT c.id FROM workspace_comments c JOIN workspace_requests r ON r.key=c.id WHERE c.thread=?1 AND (c.actor='commander' OR c.actor=?2) AND r.sequence>?3 AND (?4 IS NULL OR c.id=?4) ORDER BY r.sequence DESC LIMIT 1", params![task, main, sequence, required], |r| r.get(0)).optional()?)
}

pub(crate) fn valid_trigger(
    db: &rusqlite::Connection,
    task: &str,
    report: &str,
    trigger: &str,
) -> Result<bool> {
    let Some(main) = crate::workspace::lifecycle::main_session(db)? else {
        return Ok(false);
    };
    let Some(key) = report.strip_prefix("ws-") else {
        return Ok(false);
    };
    let repair = trigger == repair_key(task, report);
    let operation = if repair { "report" } else { "wait" };
    Ok(db.query_row("SELECT EXISTS(SELECT 1 FROM workspace_requests w JOIN workspace_comments c ON c.id=?2 JOIN workspace_requests r ON r.key=c.id WHERE w.key=?1 AND json_extract(w.request,'$.command.operation')=?5 AND c.thread=?3 AND (c.actor='commander' OR c.actor=?4) AND r.sequence>w.sequence AND (?5='report' OR json_array_length(w.request,'$.command.after') IS NULL OR json_array_length(w.request,'$.command.after')=0))", params![key, trigger, task, main, operation], |r| r.get(0))?)
}

pub(in crate::workspace::worker) fn waiting_owner(
    tasks: &[Value],
    owner: &str,
    task: &str,
) -> bool {
    tasks
        .iter()
        .find(|t| {
            t["id"] == *task
                && (t["state"]["phase"] == "waiting" || t["state"]["phase"] == "reported")
        })
        .and_then(|t| {
            t["sorties"]
                .as_array()
                .and_then(|s| s.iter().find(|s| s["id"] == t["current_sortie"]))
        })
        .is_some_and(|s| s["owner"] == *owner)
}

#[derive(Debug, PartialEq)]
pub(in crate::workspace::worker) struct Asked<'a> {
    pub(in crate::workspace::worker) report: &'a str,
    pub(in crate::workspace::worker) generation: u64,
    pub(in crate::workspace::worker) commit: Option<&'a str>,
    pub(in crate::workspace::worker) trigger: String,
}

pub(in crate::workspace::worker) fn asked<'a>(
    db: &rusqlite::Connection,
    task: &'a Value,
    tasks: &[Task],
    main: &str,
) -> Result<Option<Asked<'a>>> {
    let (Some(id), Some(report), Some(generation)) = (
        task["id"].as_str(),
        task["latest_report"].as_str(),
        task["state"]["generation"].as_u64(),
    ) else {
        return Ok(None);
    };
    let current = prerequisites::among(tasks);
    let waiting = current(id).is_some_and(|t| prerequisites::message_continues(t, &current));
    let repair = task["state"]["phase"] == "reported";
    let commit = task["reports"]
        .as_array()
        .and_then(|reports| reports.iter().find(|r| r["id"] == report))
        .and_then(|r| r["commit"].as_str());
    if !waiting && !(repair && commit.is_some()) {
        return Ok(None);
    }
    let trigger = newer(db, id, report, main, repair)?;
    Ok(trigger.map(|trigger| Asked {
        report,
        generation,
        commit,
        trigger,
    }))
}
