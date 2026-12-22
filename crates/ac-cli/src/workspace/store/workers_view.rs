use super::{Result, Value, json, standing, storage};
use crate::{
    journal,
    workspace::{
        authority, board, conversation, duty, landing, readings, threads,
        types::{Condition, Session},
    },
};
use rusqlite::Connection;
use std::{collections::BTreeSet, path::Path};

const WORKER: &str = "Worker ";

/// The rows one supervision loop decides on.
#[derive(Clone, Debug)]
pub(in crate::workspace) enum WorkerRows {
    /// Work a newer message may start again, the work its wait names, and the readings a finished worker left.
    Resume,
    /// Only the readings about workers.
    Readings,
    /// One worker with the task or conversation it is asked about.
    Worker { name: String, work: String },
}

pub(in crate::workspace) fn workers_view(root: &Path, viewer: &str) -> Result<Value> {
    let mut db = storage::read_database(&root.join("journal.sqlite3"))?;
    let tx = db.transaction()?;
    super::schema(&tx)?;
    let threads = threads::all(&tx)?;
    let questions = conversation::questions(&tx, &threads, Some(viewer))?;
    let journal = super::history::journal_current(&tx, root)?;
    let mut conditions = standing(&tx, root)?;
    duty::attach(&tx, &mut conditions)?;
    board::order(&mut conditions);
    Ok(json!({
        "view": "workers",
        "schema": "ac.workspace.v3",
        "actor": viewer,
        "journal": {"tasks": journal.tasks, "missions": journal.missions},
        "sessions": super::sessions(&tx)?,
        "grants": authority::grants(&tx)?,
        "threads": threads,
        "questions": questions,
        "conditions": conditions,
        "seat": {"automatic_queue": landing::serial::enabled()},
        "own_report_sequence": readings::report_sequence(&tx, viewer)?,
    }))
}

/// Every row here is the same row of `workers_view`; a loop never decides on one left out.
pub(in crate::workspace) fn worker_rows(
    root: &Path,
    viewer: &str,
    rows: &WorkerRows,
) -> Result<Value> {
    let mut db = storage::read_database(&root.join("journal.sqlite3"))?;
    let tx = db.transaction()?;
    super::schema(&tx)?;
    let tasks = match rows {
        WorkerRows::Resume => journal::store::query(
            &tx,
            "SELECT document FROM tasks
             WHERE json_extract(document,'$.state.phase') IN ('waiting','reported') OR id IN (
                 SELECT json_extract(p.value,'$.task') FROM tasks w,
                 json_each(w.document,'$.reports') r, json_each(r.value,'$.after') p
                 WHERE json_extract(w.document,'$.state.phase')='waiting') ORDER BY id",
            [],
        )?,
        WorkerRows::Readings => Vec::new(),
        WorkerRows::Worker { name, work } => journal::store::query(
            &tx,
            "SELECT document FROM tasks WHERE id=?2 OR id IN (
                 SELECT b.id FROM workspace_briefs b, json_each(b.document,'$.sorties') s
                 WHERE b.kind='task' AND instr(b.document,?1)>0
                 AND json_extract(s.value,'$.owner')=?1) ORDER BY id",
            [name, work],
        )?,
    };
    let (sessions, missions) = match rows {
        WorkerRows::Resume => (resumable(&tx, &tasks)?, Vec::new()),
        WorkerRows::Readings => Default::default(),
        WorkerRows::Worker { name, .. } => {
            let goals: BTreeSet<&str> = tasks.iter().map(|t| t.mission.as_str()).collect();
            (
                journal::store::query(
                    &tx,
                    "SELECT document FROM workspace_sessions WHERE id=?1",
                    [name],
                )?,
                journal::store::query(
                    &tx,
                    "SELECT document FROM missions
                     WHERE id IN (SELECT value FROM json_each(?1)) ORDER BY id",
                    [serde_json::to_string(&goals)?],
                )?,
            )
        }
    };
    let (threads, grants) = match rows {
        WorkerRows::Worker { name, work } => {
            let ids = tx
                .prepare(
                    "SELECT id FROM workspace_threads WHERE session=?1 OR id=?2
                     OR json_extract(target,'$.kind')='task' AND json_extract(target,'$.id')=?2",
                )?
                .query_map([name, work], |row| row.get(0))?
                .collect::<rusqlite::Result<Vec<String>>>()?;
            (threads::some(&tx, &ids)?, authority::held_by(&tx, name)?)
        }
        _ => Default::default(),
    };
    let questions = conversation::questions(&tx, &threads, Some(viewer))?;
    let about = |row: &Condition| match rows {
        WorkerRows::Worker { name, .. } => row
            .subject
            .strip_prefix(WORKER)
            .and_then(|rest| rest.strip_prefix(name.as_str()))
            .is_some_and(|rest| rest.starts_with(' ')),
        _ => row.subject.starts_with(WORKER),
    };
    let mut conditions = super::standing::reported(&tx, about)?;
    duty::attach(&tx, &mut conditions)?;
    board::order(&mut conditions);
    let mut journal = journal::store::current_with(&tx, root, (tasks, missions, Vec::new()))?;
    super::history::enrich(&tx, &mut journal)?;
    Ok(json!({
        "view": "workers",
        "schema": "ac.workspace.v3",
        "actor": viewer,
        "journal": {"tasks": journal.tasks, "missions": journal.missions},
        "sessions": sessions,
        "grants": grants,
        "threads": threads,
        "questions": questions,
        "conditions": conditions,
        "seat": {"automatic_queue": landing::serial::enabled()},
        "own_report_sequence": readings::report_sequence(&tx, viewer)?,
    }))
}

/// Names an automatic start has used, and whoever last held the work it would continue.
fn resumable(db: &Connection, tasks: &[journal::types::Task]) -> Result<Vec<Session>> {
    let holders: BTreeSet<&str> = tasks
        .iter()
        .flat_map(|task| {
            let owners = task.sorties.iter().map(|sortie| sortie.owner.as_str());
            owners.chain(task.reports.iter().map(|report| report.actor.as_str()))
        })
        .collect();
    journal::store::query(
        db,
        "SELECT document FROM workspace_sessions
         WHERE id GLOB 'ar-*' OR id IN (SELECT value FROM json_each(?1)) ORDER BY id",
        [serde_json::to_string(&holders)?],
    )
}
