//! Inputs to seat::available, reservation replay and peer offers. Read them together on
//! each request, without projecting comment bodies, wiki publications or audit history.
use super::{Result, Value, journal, json, storage};
use crate::workspace::{board, conversation, threads, worker};
use std::path::Path;

pub(in crate::workspace) fn seat_view(root: &Path, viewer: &str) -> Result<Value> {
    let mut db = storage::read_database(&root.join("journal.sqlite3"))?;
    let tx = db.transaction()?;
    super::schema(&tx)?;
    let journal = journal::store::current_in(&tx, root, None)?;
    let sessions = super::sessions(&tx)?;
    let threads = threads::read(&tx, |_, target| {
        let expected = match target {
            crate::workspace::types::Target::Task { id } => {
                let task = journal
                    .tasks
                    .iter()
                    .find(|t| &t.id == id)
                    .ok_or("Missing task")?;
                let mission = journal
                    .missions
                    .iter()
                    .find(|m| m.id == task.mission)
                    .ok_or("Missing mission")?;
                Some(task.basis(mission.current().revision))
            }
            _ => None,
        };
        Ok(json!({"basis":{"task":{"expected":expected}}}))
    })?;
    let questions = conversation::questions(&tx, &threads, Some(viewer))?;
    let mains = crate::workspace::lifecycle::Mains::read(&tx)?;
    let mut goals = board::goals(
        &journal,
        &threads,
        &questions,
        Default::default(),
        worker::holdings::starts(root, &journal),
        &mains,
    );
    let rev = crate::workspace::perf::installed_rev(root);
    board::pulse(
        rev.as_deref(),
        &questions,
        &questions,
        &mut goals,
        &threads,
        &journal,
        &tx,
    )?;
    let perf = crate::workspace::perf::projection(root).0;
    let next = worker::next::project(&tx, &journal, &goals, &threads, &questions, &perf, &mains)?;
    let offers = crate::workspace::idle_offer::project(&tx, &journal, threads.iter(), &goals)?;
    let status = worker::seat::status(root, &tx);
    let machines = worker::machines::project(root, &journal, &sessions, &status);

    let tasks: Vec<_> = journal.tasks.iter().map(task_view).collect();
    let missions: Vec<_> = journal
        .missions
        .iter()
        .map(|m| json!({"id":m.id,"repository":m.repository}))
        .collect();
    let questions: Vec<_> = questions
        .iter()
        .map(|q| {
            json!({
                "thread":q.question.thread, "affects":q.question.affects,
                "answer":q.answer, "current":q.current
            })
        })
        .collect();
    let goals: Vec<_> = goals
        .iter()
        .map(|g| {
            let work: Vec<_> = g
                .work
                .iter()
                .map(|w| json!({"task":w.task,"undecided":w.undecided}))
                .collect();
            json!({"mission":g.mission,"work":work})
        })
        .collect();
    Ok(json!({
        "journal":{"tasks":tasks,"missions":missions}, "sessions":sessions,
        "threads":threads, "questions":questions, "goals":goals,
        "seat":{"machines":machines}, "idle_offer":{"held":offers.held},
        "next":next
    }))
}

fn task_view(task: &journal::types::Task) -> Value {
    let reports: Vec<_> = task
        .reports
        .iter()
        .map(|r| json!({"id":r.id, "actor":r.actor, "commit":r.commit}))
        .collect();
    let revision = task.requirements();
    let mut row = json!({
        "id":task.id, "mission":task.mission, "repository":task.repository, "state":task.state,
        "title":revision.title, "requirements":revision.requirements,
        "current_sortie":task.current_sortie, "latest_report":task.latest_report,
        "sorties":task.sorties, "reports":reports
    });
    // Even a replay after the task moved needs the rejection and its original requirements.
    if let Some(last) = task.assessments.last()
        && last.verdict == journal::Verdict::Reject
    {
        row["assessments"] = json!([last]);
        row["revisions"] = json!(task.revisions);
    }
    row
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_seat_view_keeps_report_id_and_commit_for_commit_location_placement() {
        let task: journal::types::Task = serde_json::from_value(json!({
            "id":"ws-task","mission":"m1","state":{"phase":"ready","revision":1,"generation":1},
            "current_sortie":null,"latest_report":"r1",
            "revisions":[{"revision":1,"mission_revision":1,"title":"T","requirements":"R","consumer":"c",
                "authority":"a","reason":"why","actor":"commander","recorded_at":"0"}],
            "sorties":[],"assessments":[],
            "reports":[{"id":"r1","actor":"worker","sortie":"s1","basis":{"mission_revision":1,"revision":1,"generation":1},
                "outcome":"delivered","summary":"done","evidence":[],"commit":"1111111111111111111111111111111111111111","recorded_at":"0"}]
        })).unwrap();
        let row = task_view(&task);
        assert_eq!(row["reports"][0]["id"], "r1");
        assert_eq!(row["reports"][0]["commit"], "1".repeat(40));
    }
}
