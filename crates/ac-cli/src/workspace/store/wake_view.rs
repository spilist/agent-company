use super::{Result, Value, json, selection_view::Reader, storage};
use crate::journal::{Journal, generated::Phase};
use crate::workspace::{
    board, conversation, lifecycle, repositories, retro, threads,
    types::{Session, Target, Thread},
    worker,
};
use rusqlite::Connection;
use std::{collections::BTreeMap, path::Path};

pub(in crate::workspace) struct WakeReads {
    db: Connection,
    journal: Journal,
    every: Vec<Thread>,
    mains: lifecycle::Mains,
    reader: Reader,
    sessions: Vec<Session>,
    tasks: Value,
    threads: Value,
}

impl WakeReads {
    pub fn open(root: &Path) -> Result<Self> {
        let db = storage::read_database(&root.join("journal.sqlite3"))?;
        db.execute_batch("BEGIN")?;
        super::schema(&db)?;
        let every = threads::all(&db)?;
        let journal = super::history::journal_current(&db, root)?;
        let mains = lifecycle::Mains::read(&db)?;
        let tasks = journal.tasks.iter().map(|task| {
            let held = matches!(task.state.phase, Phase::Running | Phase::Waiting);
            let sorties: Vec<Value> = (task.sorties.iter().filter(|_| held))
                .map(|s| json!({"id": s.id, "owner": s.owner, "recorded_at": s.recorded_at}))
                .collect();
            json!({"id": task.id, "state": task.state, "current_sortie": task.current_sortie, "sorties": sorties})
        });
        let routed = every
            .iter()
            .filter(|t| t.session.is_some() && matches!(t.target, Target::Task { .. }))
            .map(|t| {
                json!({"id": t.id, "session": t.session, "generation": t.generation, "target": t.target})
            });
        let (tasks, threads) = (tasks.collect(), routed.collect());
        let reader = Reader::open(&db)?;
        let sessions = super::sessions(&db)?;
        Ok(Self {
            db,
            journal,
            every,
            mains,
            reader,
            sessions,
            tasks,
            threads,
        })
    }

    pub fn view(&self, root: &Path, viewer: &str) -> Result<Value> {
        let (db, journal, every) = (&self.db, &self.journal, &self.every);
        let asked = conversation::questions(db, every, Some(viewer))?;
        let mut goals = board::goals(
            journal,
            every,
            &asked,
            repositories::placement::current(db)?,
            worker::holdings::starts(root, journal),
            &self.mains,
        );
        retro::actions::annotate(db, journal, &mut goals, &self.mains)?;
        let uncovered = worker::next::uncovered(
            db,
            journal,
            &goals,
            (every, &asked),
            &self.mains,
            Some(viewer),
        )?;
        let comments = self.unread(viewer)?;
        let own = (self.reader).own(
            db,
            journal,
            (&goals, &self.sessions),
            (every, &asked),
            viewer,
        )?;
        Ok(json!({
            "view": "wake",
            "schema": "ac.workspace.v3",
            "actor": viewer,
            "journal": {"tasks": self.tasks},
            "threads": self.threads,
            "uncovered": uncovered,
            "starts": worker::seat_settings::settings(db)?,
            "comments": comments,
            "selection": own.selection,
            "rest": worker::selection::rest(&own.selection),
            "own": {"tasks": own.tasks, "threads": own.threads},
        }))
    }

    fn unread(&self, viewer: &str) -> Result<Vec<Value>> {
        let waiting: Vec<&str> = (self.journal.tasks.iter())
            .filter(|task| task.state.phase == Phase::Waiting)
            .filter(|task| {
                task.sorties
                    .iter()
                    .any(|s| Some(&s.id) == task.current_sortie.as_ref() && s.owner == viewer)
            })
            .map(|task| task.id.as_str())
            .collect();
        let held: Vec<&str> = (self.every.iter())
            .filter(|t| t.session.as_deref() == Some(viewer))
            .filter(|t| matches!(&t.target, Target::Task { id } if waiting.contains(&id.as_str())))
            .map(|t| t.id.as_str())
            .collect();
        let mut comments = super::comments_for(&self.db, &held)?;
        super::history::acknowledgements(&self.db, &mut comments)?;
        comments.retain(|c| c.actor != viewer && !c.acknowledged_by.iter().any(|s| s == viewer));
        let unread: BTreeMap<&str, &str> = comments
            .iter()
            .map(|c| (c.thread.as_str(), c.actor.as_str()))
            .collect();
        Ok(unread
            .into_iter()
            .map(|(thread, actor)| json!({"thread": thread, "actor": actor, "acknowledged_by": []}))
            .collect())
    }
}
