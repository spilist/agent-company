use super::{Result, repair_key};
use crate::journal::{prerequisites, types::Task};
use rusqlite::{OptionalExtension, params};
use serde_json::Value;

/// Requests share one sequence, unlike timestamps, even when both arrive in the same millisecond.
fn answer(
    db: &rusqlite::Connection,
    task: &str,
    report: &str,
    main: &str,
    named: Option<&str>,
) -> Result<Option<String>> {
    let Some(key) = report.strip_prefix("ws-") else {
        return Ok(None);
    };
    let repair = named == Some(&repair_key(task, report));
    let operation = if repair { "report" } else { "wait" };
    Ok(db.query_row("SELECT c.id FROM workspace_requests w JOIN workspace_comments c ON c.thread=?2 JOIN workspace_requests r ON r.key=c.id WHERE w.key=?1 AND json_extract(w.request,'$.command.operation')=?3 AND (c.actor='commander' OR c.actor=?4) AND r.sequence>w.sequence AND (?5 IS NULL OR c.id=?5) AND (?3='report' OR coalesce(json_array_length(w.request,'$.command.after'),0)=0) ORDER BY r.sequence DESC LIMIT 1", params![key, task, operation, main, named], |r| r.get(0)).optional()?)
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
    Ok(answer(db, task, report, &main, Some(trigger))?.is_some())
}

pub(in crate::workspace::worker) fn sortie_owner(task: &Value) -> Option<&str> {
    let sorties = task["sorties"].as_array()?;
    let current = sorties.iter().find(|s| s["id"] == task["current_sortie"])?;
    current["owner"].as_str()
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
        .and_then(sortie_owner)
        == Some(owner)
}

#[derive(Debug, PartialEq)]
pub(in crate::workspace::worker) struct Asked<'a> {
    pub(in crate::workspace::worker) report: &'a str,
    pub(in crate::workspace::worker) trigger: String,
}

pub(in crate::workspace::worker) fn asked<'a>(
    db: &rusqlite::Connection,
    task: &'a Value,
    tasks: &[Task],
    main: &str,
) -> Result<Option<Asked<'a>>> {
    let (Some(id), Some(report)) = (task["id"].as_str(), task["latest_report"].as_str()) else {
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
    let named = repair.then(|| repair_key(id, report));
    let trigger = answer(db, id, report, main, named.as_deref())?;
    Ok(trigger.map(|trigger| Asked { report, trigger }))
}
