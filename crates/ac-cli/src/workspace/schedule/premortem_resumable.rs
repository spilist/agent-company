use super::Result;
use crate::journal::{
    generated::Phase,
    prerequisites,
    types::{Report, Task},
};
use crate::workspace::{board, conversation, task_time, types::QuestionView, types::Thread};
use rusqlite::{Connection, OptionalExtension};
use serde_json::{Value, json};

pub(super) fn event(wait: &str) -> String {
    format!("resume-{}", crate::storage::digest(wait.as_bytes()))
}

pub(super) fn unchanged(old: &Value, now: &Value) -> bool {
    super::generated::same_observation(old["phase"] == now["phase"], old["report"] == now["report"])
}

pub(super) fn released<'a>(task: &'a Task, tasks: &[Task]) -> Option<&'a Report> {
    let current = |id: &str| {
        let found = tasks.iter().find(|t| t.id == id)?;
        Some((found.state.phase, found.state.revision))
    };
    prerequisites::current_wait(task).filter(|_| prerequisites::released(task, current))
}

pub(super) fn since<'a>(wait: &'a Report, tasks: &'a [Task]) -> &'a str {
    wait.after
        .iter()
        .filter_map(|p| tasks.iter().find(|t| t.id == p.task))
        .filter_map(|t| t.assessments.last().map(|a| a.recorded_at.as_str()))
        .fold(wait.recorded_at.as_str(), |latest, at| {
            if task_time::timestamp(at) > task_time::timestamp(latest) {
                at
            } else {
                latest
            }
        })
}

fn current(db: &Connection, id: &str) -> Result<Option<(Phase, u64)>> {
    let found: Option<(String, i64)> = db
        .query_row(
            "SELECT json_extract(document,'$.state.phase'),json_extract(document,'$.state.revision') FROM tasks WHERE id=?1",
            [id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    let Some((phase, revision)) = found else {
        return Ok(None);
    };
    Ok(Some((
        serde_json::from_value(json!(phase))?,
        u64::try_from(revision)?,
    )))
}

pub(super) fn refresh<C>(
    db: &Connection,
    threads: &[Thread<C>],
    questions: &mut Option<Vec<QuestionView>>,
    (check, wait, event, key): (&Value, &str, &str, &str),
) -> Result<()> {
    if !live(db, check, wait, event)? {
        return Ok(());
    }
    let task = check["task"].as_str().unwrap_or_default();
    if questions.is_none() {
        *questions = Some(conversation::questions(db, threads, None)?);
    }
    let asked = questions.as_deref().unwrap_or_default();
    let undecided = board::row::asks(threads, asked)
        .iter()
        .any(|(target, affects, state)| board::generated::undecided(task, target, affects, *state));
    if !undecided && super::pause(db, threads, asked, task, "", true)?.is_none() {
        db.execute("INSERT INTO live_premortems VALUES(?1)", [key])?;
    }
    Ok(())
}

fn live(db: &Connection, check: &Value, wait: &str, key: &str) -> Result<bool> {
    let Some(task) = check["task"].as_str() else {
        return Ok(false);
    };
    let found: Vec<Task> =
        crate::journal::store::query(db, "SELECT document FROM tasks WHERE id=?1", [task])?;
    let Some(work) = found.first() else {
        return Ok(false);
    };
    if work.latest_report.as_deref() != Some(wait) || event(wait) != key {
        return Ok(false);
    }
    let mut states = std::collections::HashMap::new();
    for p in prerequisites::holds(work).flat_map(|w| &w.after) {
        states.insert(p.task.clone(), current(db, &p.task)?);
    }
    Ok(prerequisites::released(work, |id| {
        states.get(id).copied().flatten()
    }))
}
