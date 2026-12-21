//! The action-relevant facts of open work as the premortem samples them. The sample stores each
//! task's observation and the goal check rebuilds it the same way; the sample covers the task only
//! while the two are equal, so a fact that changes the next action needs adding here once.
use super::Result;
use crate::journal::{Journal, types::Task};
use crate::workspace::{
    board::{self, StartHold},
    repositories,
    types::{QuestionView, Thread},
};
use rusqlite::Connection;
use serde_json::{Value, json};
use std::collections::HashMap;

/// The Board's rows for no viewer, with the landing queue's step and each report's recorded wait,
/// so a respondent's own labels never differ from the sample, and the queue evidence by report.
/// Collecting the evidence also reads the queue when serial landing is off, as the sample always has.
/// The caller reads `starts` and `installed` once, so a snapshot's board and its check agree.
pub(super) fn work(
    db: &Connection,
    journal: &Journal,
    (threads, questions): (&[Thread], &[QuestionView]),
    starts: HashMap<String, StartHold>,
    installed: Option<&str>,
) -> Result<(Vec<board::Goal>, Value)> {
    let mains = crate::workspace::lifecycle::Mains::read(db)?;
    let mut goals = board::goals(
        journal,
        threads,
        questions,
        repositories::placement::current(db)?,
        starts,
        &mains,
    );
    let records = journal.tasks.iter().map(|t| (t.id.as_str(), t)).collect();
    let mut hints = json!({});
    board::queue_steps(db, installed, &records, &mut goals, Some(&mut hints))?;
    for work in goals.iter_mut().flat_map(|g| &mut g.work) {
        if let Some(report) = records
            .get(work.task.as_str())
            .and_then(|t| t.latest_report.as_deref())
        {
            work.hold_report(db, questions, report)?;
        }
    }
    Ok((goals, hints))
}

/// One task's observation: who holds it, at which revision, what its row says to do next, and the
/// saved queue evidence of its report that the advice names. A sample from before the evidence was
/// observed lacks the key, so such a task reads changed until the next sample covers it.
pub(super) fn observation(
    task: &Task,
    work: &board::GoalWork,
    threads: &[Thread],
    hints: &Value,
) -> Value {
    let route = threads.iter().find(|t| t.id == task.id);
    let owner = task
        .sorties
        .iter()
        .find(|s| Some(&s.id) == task.current_sortie.as_ref());
    let mut seen = json!({
        "phase":work.phase,"standing":work.standing,"step":work.step(),"revision":task.state.revision,
        "generation":task.state.generation,
        "session":route.and_then(|t|t.session.as_ref()),"owner":owner.map(|s|&s.owner),
        "sortie":task.current_sortie,"judge":work.judge,"report":task.latest_report
    });
    if let Some(landing) = task
        .latest_report
        .as_deref()
        .map(|report| &hints[report])
        .filter(|landing| !landing.is_null())
    {
        seen["landing"] = landing.clone();
    }
    seen
}
