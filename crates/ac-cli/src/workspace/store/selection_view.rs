use super::{Result, Value, json, storage};
use crate::journal::{Journal, generated::Phase, prerequisites, types::Task};
use crate::workspace::{
    authority, board, conversation, idle_offer, lifecycle, perf, threads,
    types::{Capability, CommissionView, GrantView, QuestionView, Session, Target, Thread},
    worker,
};
use std::path::Path;

pub(super) struct Reader {
    grants: Vec<GrantView>,
    commissions: Vec<CommissionView>,
    main: Option<String>,
    landing: u64,
    commander: std::collections::HashMap<String, String>,
}

impl Reader {
    pub fn open(db: &rusqlite::Connection) -> Result<Self> {
        Ok(Self {
            grants: authority::grants(db)?,
            commissions: lifecycle::all(db)?,
            main: lifecycle::main_session(db)?,
            landing: crate::workspace::landing::checks::load(db)?,
            commander: worker::selection::commander_spoken(db)?,
        })
    }

    pub(super) fn rows<C>(
        &self,
        journal: &Journal,
        (goals, sessions): (&[board::Goal], &[Session]),
        (threads, questions): (&[Thread<C>], &[QuestionView]),
        taker: worker::selection::Taker,
    ) -> Vec<Value> {
        worker::selection::rows(&worker::selection::Facts {
            journal,
            goals,
            threads,
            questions,
            sessions,
            main: self.main.as_deref(),
            landing: self.landing,
            commander: &self.commander,
            taker,
        })
    }
}

pub(super) struct Own {
    pub selection: Vec<Value>,
    pub tasks: Vec<Value>,
    pub threads: Vec<Value>,
}

impl Reader {
    pub fn own<C>(
        &self,
        db: &rusqlite::Connection,
        journal: &Journal,
        (goals, sessions): (&[board::Goal], &[Session]),
        (threads, questions): (&[Thread<C>], &[QuestionView]),
        viewer: &str,
    ) -> Result<Own> {
        let company = worker::selection::company_work(&self.grants, viewer);
        let (grants, commissions) = (&self.grants, &self.commissions);
        let works =
            |task: &Task| authority::may(grants, commissions, viewer, &task.id, Capability::Work);
        let current = prerequisites::among(&journal.tasks);
        let work = (journal.tasks.iter())
            .filter(|task| {
                task.state.phase == Phase::Ready || prerequisites::released(task, &current)
            })
            .filter(|task| works(task))
            .map(|task| task.id.clone())
            .collect();
        let taker = worker::selection::Taker::Session {
            id: viewer,
            company,
            work: &work,
        };
        let selection = self.rows(journal, (goals, sessions), (threads, questions), taker);
        let own: Vec<_> = threads
            .iter()
            .filter(|t| t.session.as_deref() == Some(viewer))
            .filter(|t| matches!(t.target, Target::Task { .. }))
            .collect();
        let waiting: std::collections::HashSet<&str> = journal
            .tasks
            .iter()
            .filter(|task| task.state.phase == Phase::Waiting)
            .map(|task| task.id.as_str())
            .collect();
        let ids: Vec<&str> = own
            .iter()
            .filter(|t| matches!(&t.target, Target::Task { id } if waiting.contains(id.as_str())))
            .map(|t| t.id.as_str())
            .collect();
        let mut comments = super::comments_for(db, &ids)?;
        super::history::acknowledgements(db, &mut comments)?;
        let tasks = journal
            .tasks
            .iter()
            .filter_map(|task| {
                let threads: Vec<&str> = own
                    .iter()
                    .filter(|t| matches!(&t.target, Target::Task { id } if id == &task.id))
                    .map(|t| t.id.as_str())
                    .collect();
                let said = (threads.as_slice(), comments.as_slice());
                let unread = worker::selection::unread(task, &journal.tasks, said, viewer);
                let works = match task.state.phase {
                    Phase::Waiting => company,
                    _ => works(task),
                };
                (!threads.is_empty()).then(|| {
                    json!({"id": task.id, "state": task.state, "current_sortie": task.current_sortie,
                        "latest_report": task.latest_report, "continues": task.saved_commit(),
                        "sorties": task.sorties, "unread": unread, "works": works})
                })
            })
            .collect();
        let threads = own
            .iter()
            .map(|t| json!({"id": t.id, "target": t.target, "generation": t.generation, "session": t.session}))
            .collect();
        Ok(Own {
            selection,
            tasks,
            threads,
        })
    }
}

pub(super) struct Offered {
    pub selection: Vec<Value>,
    pub next: Option<worker::next::NextWork>,
    pub idle_offer: idle_offer::IdleOffer,
}

pub(super) fn board(
    tx: &rusqlite::Connection,
    (journal, goals, sessions): (&Journal, &[board::Goal], &[Session]),
    (every, shown, questions): (&[Thread], &[Thread], &[QuestionView]),
    (perf, reviewers, uncovered): (
        &perf::Perf,
        &std::collections::HashMap<String, String>,
        Option<&worker::next::Uncovered>,
    ),
) -> Result<Offered> {
    let taker = worker::selection::Taker::Member;
    let asked = (every, questions);
    let selection = Reader::open(tx)?.rows(journal, (goals, sessions), asked, taker);
    let next = worker::next::project(
        tx,
        journal,
        (goals, &selection),
        asked,
        perf,
        reviewers,
        uncovered,
    )?;
    let mut idle_offer = idle_offer::project(tx, journal, shown.iter(), goals)?;
    let takeable = worker::selection::candidates(&selection);
    for goal in &mut idle_offer.goals {
        goal.candidates.retain(|c| takeable.contains(&c.task));
    }
    Ok(Offered {
        selection,
        next,
        idle_offer,
    })
}

pub(in crate::workspace) fn selection_view(root: &Path, viewer: &str) -> Result<Value> {
    let mut db = storage::read_database(&root.join("journal.sqlite3"))?;
    let tx = db.transaction()?;
    super::schema(&tx)?;
    let journal = super::history::journal_current(&tx, root)?;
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
    let asked = (threads.as_slice(), questions.as_slice());
    let sessions = super::sessions(&tx)?;
    let read = (goals.as_slice(), sessions.as_slice());
    let own = Reader::open(&tx)?.own(&tx, &journal, read, asked, viewer)?;
    Ok(json!({
        "actor": viewer,
        "uncovered": worker::next::uncovered(&tx, &journal, &goals, (&threads, &questions), &mains, Some(viewer))?,
        "rest": worker::selection::rest(&own.selection),
        "selection": own.selection,
        "journal": {"tasks": own.tasks},
        "threads": own.threads,
    }))
}
