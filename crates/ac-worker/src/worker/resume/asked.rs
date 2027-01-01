use super::Result;
use crate::journal::{
    prerequisites,
    types::{Outcome, Task},
};
use crate::storage;
use ac_threads::threads::{conversation, generated::Asking};
use rusqlite::{OptionalExtension, params};
use serde_json::Value;

fn closed_trigger(question: &str) -> String {
    format!("question-closed:{question}")
}

fn question_trigger(db: &rusqlite::Connection, question: &str) -> Result<Option<String>> {
    let view = conversation::question(db, question, None)?;
    if let Some(answer) = view.answer {
        return Ok(Some(answer));
    }
    if view.question.withdrawal.is_some()
        || view.superseded_by.is_some()
        || view.state == Asking::Stale
    {
        return Ok(Some(closed_trigger(question)));
    }
    Ok(None)
}

fn question_valid(db: &rusqlite::Connection, question: &str, trigger: &str) -> Result<bool> {
    if trigger == closed_trigger(question) {
        let view = conversation::question(db, question, None)?;
        return Ok(view.answer.is_none()
            && (view.question.withdrawal.is_some()
                || view.superseded_by.is_some()
                || view.state == Asking::Stale));
    }
    Ok(db.query_row(
        "SELECT EXISTS(SELECT 1 FROM workspace_answers WHERE id=?1 AND question=?2)",
        params![trigger, question],
        |r| r.get(0),
    )?)
}

pub fn repair_key(task: &str, report: &str) -> String {
    format!(
        "repair-{}",
        &storage::digest(format!("{task}:{report}").as_bytes())[..32]
    )
}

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

pub fn valid_trigger(
    db: &rusqlite::Connection,
    task: &str,
    report: &str,
    trigger: &str,
) -> Result<bool> {
    let work: Task =
        crate::journal::store::load(db, "SELECT document FROM tasks WHERE id=?1", task)?;
    if work.latest_report.as_deref() == Some(report)
        && let Some(question) = work.reports.iter().find(|r| r.id == report).and_then(|r| {
            (r.outcome == Outcome::Waiting)
                .then_some(r.question.as_deref())
                .flatten()
        })
    {
        return question_valid(db, question, trigger);
    }
    let Some(main) = crate::lifecycle::main_session(db)? else {
        return Ok(false);
    };
    Ok(answer(db, task, report, &main, Some(trigger))?.is_some())
}

pub(in crate::worker) fn sortie_owner(task: &Value) -> Option<&str> {
    let sorties = task["sorties"].as_array()?;
    let current = sorties.iter().find(|s| s["id"] == task["current_sortie"])?;
    current["owner"].as_str()
}

pub(in crate::worker) fn waiting_owner(tasks: &[Value], owner: &str, task: &str) -> bool {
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
pub(in crate::worker) struct Asked<'a> {
    pub(in crate::worker) report: &'a str,
    pub(in crate::worker) trigger: String,
}

pub(in crate::worker) fn asked<'a>(
    db: &rusqlite::Connection,
    task: &'a Value,
    tasks: &[Task],
    main: &str,
) -> Result<Option<Asked<'a>>> {
    let (Some(id), Some(report)) = (task["id"].as_str(), task["latest_report"].as_str()) else {
        return Ok(None);
    };
    let current = prerequisites::among(tasks);
    let unheld = current(id).is_some_and(|t| prerequisites::unheld(t, &current));
    let question = current(id)
        .and_then(prerequisites::current_wait)
        .and_then(|w| {
            (w.outcome == Outcome::Waiting)
                .then_some(w.question.as_deref())
                .flatten()
        })
        .filter(|_| unheld);
    let waiting = current(id).is_some_and(|t| prerequisites::message_continues(t, &current));
    let repair = task["state"]["phase"] == "reported";
    let commit = task["reports"]
        .as_array()
        .and_then(|reports| reports.iter().find(|r| r["id"] == report))
        .and_then(|r| r["commit"].as_str());
    if question.is_none() && !waiting && !(repair && commit.is_some()) {
        return Ok(None);
    }
    let trigger = if let Some(question) = question {
        question_trigger(db, question)?
    } else {
        let named = repair.then(|| repair_key(id, report));
        answer(db, id, report, main, named.as_deref())?
    };
    Ok(trigger.map(|trigger| Asked { report, trigger }))
}
