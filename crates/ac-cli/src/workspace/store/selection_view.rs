//! `GET state?select=true`: the shared selection rows and the reader's own routes, sorties and
//! unread comments, read together in one read transaction without comment bodies.
use super::{Result, Value, journal, json, storage};
use crate::workspace::{
    authority, board, conversation, lifecycle, threads,
    types::{Capability, Target},
    worker,
};
use std::path::Path;

pub(in crate::workspace) fn selection_view(root: &Path, viewer: &str) -> Result<Value> {
    let mut db = storage::read_database(&root.join("journal.sqlite3"))?;
    let tx = db.transaction()?;
    super::schema(&tx)?;
    let journal = journal::store::current_in(&tx, root, None)?;
    let sessions = super::sessions(&tx)?;
    let threads = threads::read(&tx, |_, _| Ok(()))?;
    let questions = conversation::questions(&tx, &threads, Some(viewer))?;
    let mains = lifecycle::Mains::read(&tx)?;
    let goals = board::goals(
        &journal,
        &threads,
        &questions,
        crate::workspace::repositories::placement::current(&tx)?,
        worker::holdings::starts(root, &journal),
        &mains,
    );
    let main = lifecycle::main_session(&tx)?;
    let commander = worker::selection::commander_spoken(&tx)?;
    // The tasks this reader's `work` authority covers, found the way `take` finds it.
    let mut work = std::collections::HashSet::new();
    for task in &journal.tasks {
        if task.state.phase != crate::journal::generated::Phase::Ready {
            continue;
        }
        let key = Target::Task {
            id: task.id.clone(),
        }
        .key();
        if authority::find(&tx, viewer, Some(&key), Capability::Work)?.is_some() {
            work.insert(task.id.clone());
        }
    }
    let rows = worker::selection::rows(&worker::selection::Facts {
        journal: &journal,
        goals: &goals,
        threads: &threads,
        questions: &questions,
        sessions: &sessions,
        main: main.as_deref(),
        landing: crate::workspace::landing::checks::load(&tx)?,
        commander: &commander,
        taker: worker::selection::Taker::Session {
            id: viewer,
            company: worker::selection::company_work(&tx, viewer)?,
            work: &work,
        },
    });
    let own: Vec<_> = threads
        .iter()
        .filter(|t| t.session.as_deref() == Some(viewer))
        .filter(|t| matches!(t.target, Target::Task { .. }))
        .collect();
    let tasks: Vec<Value> = journal
        .tasks
        .iter()
        .filter(|task| {
            own.iter()
                .any(|t| matches!(&t.target, Target::Task { id } if id == &task.id))
        })
        .map(|task| {
            json!({"id": task.id, "state": task.state, "current_sortie": task.current_sortie,
                "sorties": task.sorties})
        })
        .collect();
    let ids: Vec<&str> = own.iter().map(|t| t.id.as_str()).collect();
    let mut comments = super::comments_for(&tx, &ids)?;
    super::history::acknowledgements(&tx, &mut comments)?;
    let comments: Vec<Value> = comments
        .iter()
        .map(
            |c| json!({"thread": c.thread, "actor": c.actor, "acknowledged_by": c.acknowledged_by}),
        )
        .collect();
    let own: Vec<Value> = own
        .iter()
        .map(|t| json!({"id": t.id, "target": t.target, "generation": t.generation, "session": t.session}))
        .collect();
    Ok(json!({
        "actor": viewer,
        "rest": worker::selection::rest(&rows),
        "selection": rows,
        "journal": {"tasks": tasks},
        "threads": own,
        "comments": comments,
    }))
}
