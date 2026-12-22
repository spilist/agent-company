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
pub(super) fn work(
    db: &Connection,
    journal: &Journal,
    (threads, questions): (&[Thread], &[QuestionView]),
    starts: HashMap<String, StartHold>,
    installed: Option<&str>,
) -> Result<(Vec<board::Goal>, Facts)> {
    let mains = crate::workspace::lifecycle::Mains::read(db)?;
    let reviewers = crate::workspace::store::reviewers(
        &crate::workspace::authority::standing(db)?,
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
pub(super) struct Facts {
    pub hints: Value,
    reviewers: HashMap<String, String>,
}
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
pub(super) fn holds(stored: &Value, now: &Value, sampled_landing: Option<&Value>) -> bool {
    let (Some(stored), Some(now)) = (stored.as_object(), now.as_object()) else {
        return false;
    };
    let reported = now.get("phase") == Some(&json!("reported"));
    stored.keys().all(|key| now.contains_key(key))
        && now
            .iter()
            .all(|(key, value)| match (stored.get(key), key.as_str()) {
                (Some(old), _) => old == value,
                (None, "landing") => sampled_landing.unwrap_or(&Value::Null) == value,
                (None, "reviewer") => !(reported && value.is_null()),
                (None, _) => false,
            })
}
