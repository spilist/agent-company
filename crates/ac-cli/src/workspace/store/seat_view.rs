//! Inputs to seat::available, reservation replay and peer offers. Read them together on
//! each request, without projecting comment bodies, wiki publications or audit history.
use super::{Result, Value, journal, json, storage};
use crate::workspace::{board, conversation, threads, worker};
use std::path::Path;

pub(in crate::workspace) fn seat_view(root: &Path, viewer: &str) -> Result<Value> {
    let mut db = storage::read_database(&root.join("journal.sqlite3"))?;
    let tx = db.transaction()?;
    super::schema(&tx)?;
    seat_view_in(&tx, root, viewer)
}

pub(in crate::workspace) fn seat_view_in(
    tx: &rusqlite::Connection,
    root: &Path,
    viewer: &str,
) -> Result<Value> {
    let journal = journal::store::current_in(tx, root, None)?;
    let sessions = super::sessions(tx)?;
    let threads = threads::read(tx, |_, target| {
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
    let questions = conversation::questions(tx, &threads, Some(viewer))?;
    let goals = board::goals(
        &journal,
        &threads,
        &questions,
        Default::default(),
        worker::holdings::starts(root, &journal),
        &crate::workspace::lifecycle::Mains::read(tx)?,
    );
    let rows = super::selection_view::Reader::open(tx)?.rows(
        &journal,
        (&goals, &sessions),
        (&threads, &questions),
        worker::selection::Taker::Member,
    );
    let order: Vec<_> = rows.iter().map(|row| &row["task"]).collect();
    let released: Vec<_> = rows
        .iter()
        .filter(|row| {
            row["phase"] == "waiting"
                && row["blocked"]
                    .as_array()
                    .is_some_and(|blocks| blocks.iter().all(|block| block["code"] == "start_held"))
        })
        .map(|row| &row["task"])
        .collect();
    let offers = crate::workspace::idle_offer::project(tx, &journal, threads.iter(), &goals)?;
    let settings = worker::seat_settings::settings(tx)?;
    let machines = worker::machines::project(root, &journal, &sessions, &settings);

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
                "answer":q.answer, "current":q.current, "state":q.state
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
        "threads":threads, "questions":questions, "goals":goals, "order":order, "released":released,
        "seat":{"machines":machines,"automatic_queue":crate::workspace::landing::queue::enabled()}, "idle_offer":{"held":offers.held}
    }))
}

fn task_view(task: &journal::types::Task) -> Value {
    let reports: Vec<_> = task
        .reports
        .iter()
        .map(|r| json!({"id":r.id, "actor":r.actor, "outcome":r.outcome}))
        .collect();
    let revision = task.requirements();
    let mut row = json!({
        "id":task.id, "mission":task.mission, "repository":task.repository, "state":task.state,
        "title":revision.title, "requirements":revision.requirements,
        "current_sortie":task.current_sortie, "latest_report":task.latest_report,
        "continues":task.saved_commit(), "sorties":task.sorties, "reports":reports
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
    fn the_seat_view_names_the_saved_commit_for_a_worker_on_another_machine() {
        let task: journal::types::Task = serde_json::from_value(json!({
            "id":"ws-task","mission":"m1","state":{"phase":"ready","revision":1,"generation":1},
            "current_sortie":null,"latest_report":null,
            "revisions":[{"revision":1,"mission_revision":1,"title":"T","requirements":"R","consumer":"c",
                "authority":"a","reason":"why","actor":"commander","recorded_at":"0"}],
            "sorties":[],"assessments":[],
            "reports":[{"id":"r1","actor":"worker","sortie":"s1","basis":{"mission_revision":1,"revision":1,"generation":1},
                "outcome":"waiting","summary":"","evidence":[],"commit":"c1","recorded_at":"0"}]
        })).unwrap();
        let projected = task_view(&task);
        assert_eq!(projected["continues"], "c1");
        assert_eq!(projected["reports"][0]["id"], "r1");
    }
}
