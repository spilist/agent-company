use crate::journal::{Command as JournalCommand, Expected, types::Task};
use crate::workspace::{
    Result, authority, board, conversation, lifecycle, threads,
    types::{Command, Request},
    worker::selection::{company_work, recovery_basis},
};
use rusqlite::{Connection, OptionalExtension};
use serde_json::Value;
use std::path::Path;

pub(super) fn assign_recovery(
    db: &Connection,
    thread: &str,
    worker: &str,
    expected: Option<Expected>,
    report: &str,
) -> Result<()> {
    let task = threads::subject_task(db, thread)?.ok_or("A recovery needs a task")?;
    if task.id != thread
        || expected.is_none()
        || recovery_basis(db, &task, worker, report)? != expected
    {
        return Err(
            "The worker, report, task or prerequisites changed. Read the task again".into(),
        );
    }
    Ok(())
}

pub(super) fn resume_pickup(
    db: &Connection,
    request: &Request,
    assigned: Option<&str>,
) -> Result<Option<bool>> {
    let Command::Take { task, expected } = &request.command else {
        return Ok(None);
    };
    let recovery: Option<String> = db
        .query_row(
            "SELECT json_extract(request,'$.command') FROM workspace_requests
         JOIN workspace_threads t ON t.id=?1
         WHERE json_extract(request,'$.command.operation') IN ('assign','return_thread')
           AND json_extract(request,'$.command.thread')=?1
           AND json_extract(request,'$.command.seat_ready')=1
           AND json_extract(request,'$.command.resume_report') IS NOT NULL
           AND json_extract(receipt,'$.result.generation')=t.generation
         ORDER BY sequence DESC LIMIT 1",
            [task],
            |row| row.get(0),
        )
        .optional()?;
    let routed = assigned == Some(request.actor.as_str());
    if let Some(command) = recovery {
        let Command::Assign {
            expected: basis,
            resume_report: Some(report),
            session,
            ..
        } = serde_json::from_str(&command)?
        else {
            return Err("Invalid recovery assignment".into());
        };
        if !routed || session.as_deref() != assigned || basis != Some(*expected) {
            return Ok(Some(false));
        }
        assign_recovery(db, task, &request.actor, basis, &report)?;
        return Ok(Some(true));
    }
    let waiting: bool = db.query_row(
        "SELECT EXISTS(SELECT 1 FROM tasks WHERE id=?1 AND document->>'$.state.phase'='waiting')",
        [task],
        |row| row.get(0),
    )?;
    if !waiting {
        return Ok(None);
    }
    Ok(Some(
        routed || company_work(&authority::grants(db)?, &request.actor),
    ))
}

pub(super) fn company_main_pickup(
    db: &Connection,
    request: &Request,
    assigned: Option<&str>,
) -> Result<bool> {
    if !matches!(request.command, Command::Take { .. }) {
        return Ok(false);
    }
    let Some(main) = lifecycle::main_session(db)? else {
        return Ok(false);
    };
    let Some(thread) = request.command.thread() else {
        return Ok(false);
    };
    let main_route: bool = db.query_row(
        "SELECT route_role IS 'main' FROM workspace_threads WHERE id=?1",
        [thread],
        |row| row.get(0),
    )?;
    Ok(main_route
        && assigned == Some(main.as_str())
        && assigned != Some(&request.actor)
        && company_work(&authority::grants(db)?, &request.actor))
}

pub(super) fn company_route_return(
    db: &Connection,
    request: &Request,
    assigned: Option<&str>,
) -> Result<bool> {
    let Command::ReturnThread { session, .. } = &request.command else {
        return Ok(false);
    };
    Ok(session == &request.actor
        && assigned == Some(request.actor.as_str())
        && company_work(&authority::grants(db)?, &request.actor))
}

pub(super) fn hold_report(db: &Connection, task: &str) -> Result<()> {
    let found: Vec<Task> =
        crate::journal::store::query(db, "SELECT document FROM tasks WHERE id=?1", [task])?;
    match found.first() {
        Some(work) if work.state.phase == crate::journal::generated::Phase::Waiting => {
            refuse_undecided(db, task)
        }
        _ => Ok(()),
    }
}

pub(super) fn check_pickup(db: &Connection, task: &str) -> Result<()> {
    if threads::held(db, task)? > 0 {
        return Err(format!("The conversation for {task} is on hold").into());
    }
    refuse_undecided(db, task)
}

fn refuse_undecided(db: &Connection, task: &str) -> Result<()> {
    let threads = threads::all(db)?;
    let questions = conversation::questions(db, &threads, None)?;
    let undecided =
        board::row::asks(&threads, &questions)
            .iter()
            .any(|(target, affects, state)| {
                matches!(
                    state,
                    threads::generated::Asking::Waiting | threads::generated::Asking::Yours
                ) && crate::workspace::generated::undecided(task, target, affects, *state)
            });
    if undecided {
        return Err(format!(
            "A current question about {task} needs its answer before the task can proceed"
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
    check_pickup(db, task)?;
    let current: Task =
        crate::journal::store::load(db, "SELECT document FROM tasks WHERE id=?1", task)?;
    if current.state.phase == crate::journal::generated::Phase::Ready
        && current.reports.last().is_some_and(|r| {
            r.outcome == crate::journal::types::Outcome::Returned
                && r.basis.revision == current.state.revision
                && r.actor == request.actor
        })
    {
        return Err(
            "Another member must take a returned handback before it can return again".into(),
        );
    }
    let claim = JournalCommand::Claim {
        task: task.clone(),
        expected: *expected,
    };
    let mut result = run("", claim)?;
    result["handoff"] = crate::workspace::worker::handoff_branch(&request.actor, task).into();
    let taken: Task =
        crate::journal::store::load(db, "SELECT document FROM tasks WHERE id=?1", task)?;
    if let Some(commit) = taken.saved_commit() {
        result["continues"] = crate::workspace::worker::continue_from(commit).into();
    }
    if route.reroute
        || route.resume
        || company_work(&authority::held_by(db, &request.actor)?, &request.actor)
    {
        threads::route(db, task, Some(&request.actor))?;
    }
    crate::workspace::verdict_delivery::deliver_verdict(db, request, task, at, &mut result)?;
    Ok(result)
}
