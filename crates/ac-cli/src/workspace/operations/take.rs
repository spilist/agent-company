use crate::journal::{Command as JournalCommand, types::Task};
use crate::workspace::{
    Result, board, conversation, threads,
    types::{Command, Request},
};
use rusqlite::{Connection, OptionalExtension};
use serde_json::Value;
use std::path::Path;

pub(super) fn resume_pickup(
    db: &Connection,
    request: &Request,
    assigned: Option<&str>,
) -> Result<Option<bool>> {
    let Command::Take { task, .. } = &request.command else {
        return Ok(None);
    };
    let phase: Option<String> = db
        .query_row(
            "SELECT json_extract(document,'$.state.phase') FROM tasks WHERE id=?1",
            [task],
            |row| row.get(0),
        )
        .optional()?;
    if phase.as_deref() != Some("waiting") {
        return Ok(None);
    }
    Ok(Some(
        assigned == Some(request.actor.as_str())
            || crate::workspace::worker::selection::company_work(
                &crate::workspace::authority::grants(db)?,
                &request.actor,
            ),
    ))
}

pub(super) fn hold_report(db: &Connection, task: &str) -> Result<()> {
    let found: Vec<Task> =
        crate::journal::store::query(db, "SELECT document FROM tasks WHERE id=?1", [task])?;
    match found.first() {
        Some(work) if crate::journal::prerequisites::holds(work).next().is_some() => {
            refuse_undecided(db, task)
        }
        _ => Ok(()),
    }
}

fn refuse_undecided(db: &Connection, task: &str) -> Result<()> {
    let threads = threads::all(db)?;
    let questions = conversation::questions(db, &threads, None)?;
    let undecided = board::row::asks(&threads, &questions)
        .iter()
        .any(|(target, affects, state)| board::generated::undecided(task, target, affects, *state));
    if undecided {
        return Err(format!(
            "A current question about {task} needs its answer before the wait resumes"
        )
        .into());
    }
    Ok(())
}

pub(super) struct Route {
    pub reroute: bool,
    pub resume: bool,
}

pub(super) fn take(
    db: &Connection,
    root: &Path,
    request: &Request,
    route: Route,
    at: &str,
    run: &dyn Fn(&str, JournalCommand) -> Result<Value>,
) -> Result<Value> {
    let Command::Take { task, expected } = &request.command else {
        return Err("A take is required".into());
    };
    crate::workspace::worker::machines::retire::check_take(db, root, &request.actor)?;
    if route.resume {
        refuse_undecided(db, task)?;
    }
    let claim = JournalCommand::Claim {
        task: task.clone(),
        expected: *expected,
    };
    let mut result = run("", claim)?;
    result["handoff"] =
        crate::workspace::report_commit::handoff_branch(&request.actor, task).into();
    let taken: Task =
        crate::journal::store::load(db, "SELECT document FROM tasks WHERE id=?1", task)?;
    if let Some(commit) = taken.saved_commit() {
        result["continues"] = crate::workspace::report_commit::continue_from(commit).into();
    }
    if route.reroute || route.resume {
        threads::route(db, task, Some(&request.actor))?;
    }
    crate::workspace::verdict_delivery::deliver_verdict(db, request, task, at, &mut result)?;
    Ok(result)
}
