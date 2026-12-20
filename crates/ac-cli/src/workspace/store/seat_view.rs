//! Inputs to seat::available, reservation replay and peer offers. Read them together on
//! each request, without projecting comment bodies, wiki publications or audit history.
use super::{Result, Value, journal, json, storage};
use crate::workspace::{board, conversation, threads, worker};
use std::path::Path;

pub(in crate::workspace) fn seat_view(root: &Path, viewer: &str) -> Result<Value> {
    let mut db = storage::read_database(&root.join("journal.sqlite3"))?;
    let tx = db.transaction()?;
    super::schema(&tx)?;
    seat_view_in(root, &tx, viewer)
}

pub(in crate::workspace) fn seat_view_in(
    root: &Path,
    tx: &rusqlite::Connection,
    viewer: &str,
) -> Result<Value> {
    let journal = super::read_journal(tx, root)?;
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
    let mains = crate::workspace::lifecycle::Mains::read(tx)?;
    let mut goals = board::goals(
        &journal,
        &threads,
        &questions,
        crate::workspace::repositories::placement::current(tx)?,
        worker::holdings::starts(root, &journal),
        &mains,
    );
    let installed = crate::workspace::perf::installed_rev(root);
    crate::workspace::board::selection_pulse(
        installed.as_deref(),
        &questions,
        &mut goals,
        &journal,
        tx,
    )?;
    let landing_full =
        worker::generated::landing_full(crate::workspace::landing::checks::load(tx)?);
    let selection = worker::selection::rows(
        &journal,
        &goals,
        threads.iter(),
        &questions,
        &sessions,
        mains.live.as_deref(),
        landing_full,
    );
    let offers = crate::workspace::idle_offer::project(tx, &journal, threads.iter(), &goals)?;
    let status = worker::seat::status(root, tx);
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
        "selection":selection,
        "seat":{"machines":machines}, "idle_offer":{"held":offers.held}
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

    #[test]
    fn the_narrow_seat_view_and_the_board_share_the_same_selection_grounds() {
        if std::env::var_os("AC_SEAT_VIEW_FIXTURE").is_none() {
            let dir = tempfile::tempdir().unwrap();
            let test = std::thread::current();
            let child = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", test.name().unwrap(), "--nocapture"])
                .env("AC_SEAT_VIEW_FIXTURE", "1")
                .env("AC_REPOSITORIES", dir.path().join("repositories.json"))
                .output()
                .unwrap();
            assert!(
                child.status.success()
                    && String::from_utf8_lossy(&child.stdout).contains("1 passed"),
                "{child:?}"
            );
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        crate::workspace::store::initialize(root).unwrap();
        let request: crate::workspace::types::Request = serde_json::from_value(json!({
            "key":"open-selection","actor":"commander",
            "command":{"operation":"open","title":"Shared grounds",
                "body":"Pick one.","requirements":"1. Counterexample: hidden blockers",
                "consumer":"commander","session":null}
        }))
        .unwrap();
        crate::workspace::store::apply(root, &request, "authenticated_workspace").unwrap();
        let db = rusqlite::Connection::open(root.join("journal.sqlite3")).unwrap();
        db.execute("DELETE FROM workspace_repositories", [])
            .unwrap();
        drop(db);
        let narrow = seat_view(root, "commander").unwrap();
        let full = crate::workspace::store::show(root, None, Some("commander")).unwrap();
        assert_eq!(narrow["selection"], json!(full.selection));
        let row = &narrow["selection"][0];
        assert_eq!(row["candidate"], true);
        assert!(row["goal"]["remaining"].is_array());
        assert!(row["blocked"].as_array().is_some_and(Vec::is_empty));
        assert!(narrow.get("comments").is_none());
        assert!(narrow.get("wiki").is_none());
    }
}
