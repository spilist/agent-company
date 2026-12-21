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
) -> Result<(Vec<board::Goal>, Facts)> {
    let mains = crate::workspace::lifecycle::Mains::read(db)?;
    let reviewers = crate::workspace::store::reviewers(
        &crate::workspace::authority::grants(db)?,
        &crate::workspace::lifecycle::all(db)?,
        journal,
        &mains,
    );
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
    Ok((goals, Facts { hints, reviewers }))
}

/// What the rows alone do not say: the queue evidence by report, and each report's designated
/// reviewer with current assessment authority, whose absence turns the next action into a hold.
pub(super) struct Facts {
    pub hints: Value,
    reviewers: HashMap<String, String>,
}

/// One task's observation: who holds it, at which revision, what its row says to do next, the
/// saved queue evidence its advice names and who may assess its report now. Every key is always
/// written, so a missing key marks a sample written before that fact was observed.
pub(super) fn observation(
    task: &Task,
    work: &board::GoalWork,
    threads: &[Thread],
    facts: &Facts,
) -> Value {
    let route = threads.iter().find(|t| t.id == task.id);
    let owner = task
        .sorties
        .iter()
        .find(|s| Some(&s.id) == task.current_sortie.as_ref());
    let landing = task
        .latest_report
        .as_deref()
        .map_or(Value::Null, |report| facts.hints[report].clone());
    json!({
        "phase":work.phase,"standing":work.standing,"step":work.step(),"revision":task.state.revision,
        "generation":task.state.generation,
        "session":route.and_then(|t|t.session.as_ref()),"owner":owner.map(|s|&s.owner),
        "sortie":task.current_sortie,"judge":work.judge,"report":task.latest_report,
        "landing":landing,"reviewer":facts.reviewers.get(&task.id)
    })
}

/// Whether a stored observation still holds. A key an older sample lacks is compared with what
/// that sample recorded elsewhere (its report row's `landing`), or else left out: the sample never
/// claimed it.
pub(super) fn holds(stored: &Value, now: &Value, sampled_landing: Option<&Value>) -> bool {
    let (Some(stored), Some(now)) = (stored.as_object(), now.as_object()) else {
        return false;
    };
    stored.keys().all(|key| now.contains_key(key))
        && now.iter().all(|(key, value)| match stored.get(key) {
            Some(old) => old == value,
            None if key == "landing" => sampled_landing.unwrap_or(&Value::Null) == value,
            None => true,
        })
}
