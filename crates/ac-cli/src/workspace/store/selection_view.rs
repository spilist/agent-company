use super::{Result, Value, json, storage};
use crate::journal::{Journal, generated::Phase, prerequisites};
use crate::workspace::{
    authority, board, conversation, idle_offer, lifecycle, perf, threads,
    types::{Capability, CommissionView, GrantView, QuestionView, Session, Target, Thread},
    worker,
};
use std::path::Path;

fn rows<C>(
    tx: &rusqlite::Connection,
    journal: &Journal,
    (goals, sessions): (&[board::Goal], &[Session]),
    (threads, questions): (&[Thread<C>], &[QuestionView]),
    taker: worker::selection::Taker,
) -> Result<Vec<Value>> {
    let main = lifecycle::main_session(tx)?;
    Ok(worker::selection::rows(&worker::selection::Facts {
        journal,
        goals,
        threads,
        questions,
        sessions,
        main: main.as_deref(),
        landing: crate::workspace::landing::checks::load(tx)?,
        commander: &worker::selection::commander_spoken(tx)?,
        taker,
    }))
}

pub(super) struct Offered {
    pub selection: Vec<Value>,
    pub next: Option<worker::next::NextWork>,
    pub idle_offer: idle_offer::IdleOffer,
}

pub(super) fn board(
    tx: &rusqlite::Connection,
    (journal, goals, sessions): (&Journal, &[board::Goal], &[Session]),
    (every, shown, questions): (&[Thread], &[board::ThreadView], &[QuestionView]),
    (perf, reviewers, uncovered): (
        &perf::Perf,
        &std::collections::HashMap<String, String>,
        Option<&worker::next::Uncovered>,
    ),
) -> Result<Offered> {
    let taker = worker::selection::Taker::Member;
    let asked = (every, questions);
    let selection = rows(tx, journal, (goals, sessions), asked, taker)?;
    let next = worker::next::project(
        tx,
        journal,
        (goals, &selection),
        asked,
        perf,
        reviewers,
        uncovered,
    )?;
    let mut idle_offer = idle_offer::project(tx, journal, shown.iter().map(|t| &t.thread), goals)?;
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
    let grants = authority::grants(&tx)?;
    let commissions = lifecycle::all(&tx)?;
    let mut work = std::collections::HashSet::new();
    for task in &journal.tasks {
        if task.state.phase != Phase::Ready
            && !prerequisites::released(task, prerequisites::among(&journal.tasks))
        {
            continue;
        }
        if authority::may(&grants, &commissions, viewer, &task.id, Capability::Work) {
            work.insert(task.id.clone());
        }
    }
    let taker = worker::selection::Taker::Session {
        id: viewer,
        company: worker::selection::company_work(&grants, viewer),
        work: &work,
    };
    let rows = rows(
        &tx,
        &journal,
        (&goals, &sessions),
        (&threads, &questions),
        taker,
    )?;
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
    let mut comments = super::comments_for(&tx, &ids)?;
    super::history::acknowledgements(&tx, &mut comments)?;
    let main = lifecycle::main_session(&tx)?;
    let tasks: Vec<Value> = journal
        .tasks
        .iter()
        .filter_map(|task| {
            let threads: Vec<&str> = own
                .iter()
                .filter(|t| matches!(&t.target, Target::Task { id } if id == &task.id))
                .map(|t| t.id.as_str())
                .collect();
            let said = (threads.as_slice(), comments.as_slice());
            let unread =
                worker::selection::unread(task, &journal.tasks, said, (viewer, main.as_deref()));
            (!threads.is_empty()).then(|| {
                json!({"id": task.id, "state": task.state, "current_sortie": task.current_sortie,
                    "sorties": task.sorties, "unread": unread})
            })
        })
        .collect();
    let own: Vec<Value> = own
        .iter()
        .map(|t| json!({"id": t.id, "target": t.target, "generation": t.generation, "session": t.session}))
        .collect();
    let assess = assess(
        &tx,
        (&journal, &mains),
        &threads,
        (viewer, &grants, &commissions),
    )?;
    Ok(json!({
        "actor": viewer,
        "assess": assess,
        "uncovered": worker::next::uncovered(&tx, &journal, &goals, (&threads, &questions), &mains, Some(viewer))?,
        "rest": worker::selection::rest(&rows),
        "selection": rows,
        "journal": {"tasks": tasks},
        "threads": own,
    }))
}

/// The reports the viewer may judge, read under the holds the board itself applies to every
/// question: a report still in the landing queue or held on a recorded wait is nobody's to judge.
fn assess(
    tx: &rusqlite::Connection,
    (journal, mains): (&Journal, &lifecycle::Mains),
    threads: &[Thread<()>],
    (viewer, grants, commissions): (&str, &[GrantView], &[CommissionView]),
) -> Result<Vec<Value>> {
    let granted: std::collections::HashSet<&str> = journal
        .tasks
        .iter()
        .filter(|task| {
            task.state.phase == Phase::Reported
                && mains.may_judge(viewer, task)
                && authority::may(grants, commissions, viewer, &task.id, Capability::Assess)
        })
        .map(|task| task.id.as_str())
        .collect();
    if granted.is_empty() {
        return Ok(Vec::new());
    }
    let asked = conversation::questions(tx, threads, None)?;
    let mut goals = board::goals(
        journal,
        threads,
        &asked,
        Default::default(),
        Default::default(),
        mains,
    );
    let records = journal.tasks.iter().map(|t| (t.id.as_str(), t)).collect();
    board::queue_steps(tx, None, &records, &mut goals, None)?;
    for work in goals.iter_mut().flat_map(|g| &mut g.work) {
        if let Some(report) = records
            .get(work.task.as_str())
            .and_then(|t| t.latest_report.as_deref())
        {
            work.hold_report(tx, &asked, report)?;
        }
    }
    let ids: Vec<&str> = threads
        .iter()
        .filter(|t| threads::own_task(t).is_some_and(|id| granted.contains(id)))
        .map(|t| t.id.as_str())
        .collect();
    let comments = super::comments_for(tx, &ids)?;
    let mut found = worker::selection::assessments(
        (journal, &goals, mains),
        (threads, &comments),
        (viewer, &granted),
    );
    for row in &mut found {
        let text = |key: &str| row[key].as_str().unwrap_or("").to_owned();
        let (task, report, basis) = (text("task"), text("report"), text("basis"));
        let key = report.strip_prefix("ws-").unwrap_or(&report);
        if let Some(linked) = lifecycle::linked_correction(tx, &task, key)? {
            row["basis"] = format!("{basis} {linked}").into();
        }
    }
    Ok(found)
}
