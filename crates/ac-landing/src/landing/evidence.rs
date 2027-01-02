//! Inputs to review and installation decisions.
use super::Result;
use crate::{
    board::{comments, history},
    conversation, lifecycle, storage, threads,
};
use rusqlite::Connection;
use serde_json::Value;
use std::path::Path;

// Reuse the selecting transaction when present; merge and install checks open a fresh
// snapshot. Inside the tick it also sees the tick's own uncommitted landing rows, which
// no decision input reads.
pub(super) fn decision_view(root: &Path, actor: &str) -> Result<Value> {
    let mut db = storage::read_database(&root.join("journal.sqlite3"))?;
    let tx = db.transaction()?;
    in_transaction(&tx, root, actor)
}

fn main_state(db: &Connection) -> Result<(u64, Value)> {
    let (age, decisions): (i64, String) = db.query_row(
        "SELECT (SELECT unixepoch('now')-COALESCE(unixepoch((SELECT json_extract(receipt,'$.recorded_at') FROM workspace_requests r WHERE ((json_extract(r.request,'$.actor')=?1 AND json_extract(r.receipt,'$.origin') IS NULL) OR (json_extract(r.request,'$.acting')=?1 AND json_extract(r.receipt,'$.origin') IS NULL) OR (json_extract(r.request,'$.command.operation')='bind' AND json_extract(r.request,'$.command.session')=?1)) ORDER BY r.sequence DESC LIMIT 1)),unixepoch('now'))), COALESCE((SELECT json_group_array(json_array(c.thread,c.report)) FROM workspace_comments c WHERE json_extract(c.source,'$.kind')='landing_review' AND (json_extract(c.source,'$.record.main')=1 OR json_extract(c.source,'$.record.stand_in')=1) AND NOT EXISTS(SELECT 1 FROM workspace_requests r WHERE r.key=c.id AND json_extract(r.receipt,'$.origin')='landing')),'[]')",
        [&lifecycle::officer_session(db)?],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    let quiet = u64::try_from(age.max(0))?.saturating_mul(1000);
    Ok((quiet, serde_json::from_str(&decisions)?))
}

pub(super) fn in_transaction(db: &Connection, root: &Path, actor: &str) -> Result<Value> {
    crate::session_list::schema(db)?;
    let (main_quiet_ms, main_decisions) = main_state(db)?;
    let mut threads = threads::all(db)?;
    // A question in another conversation can still hold this report. Answers,
    // later commander comments and review records are read on the task itself.
    let questions = conversation::questions(db, &threads, Some(actor))?;
    let journal = history::journal(db, root)?;
    // Every task stays, so an ineligible one is held with its own reason.
    threads.retain(|thread| journal.tasks.iter().any(|t| t.id == thread.id));
    let reported: Vec<_> = threads
        .iter()
        .filter(|thread| {
            journal.tasks.iter().any(|t| {
                t.id == thread.id && t.state.phase == crate::journal::generated::Phase::Reported
            })
        })
        .cloned()
        .collect();
    Ok(serde_json::json!({
        "actor": actor,
        "main_brief": {"main_session": lifecycle::officer_session(db)?},
        "journal": {"tasks": journal.tasks, "missions": journal.missions},
        "threads": threads, "questions": questions,
        "comments": comments::read_comments(db, &reported)?,
        "main_quiet_ms": main_quiet_ms,
        "main_decisions": main_decisions,
    }))
}

#[test]
fn only_what_main_itself_does_ends_its_silence() {
    let board = super::tests::Board::new(&["task"]);
    board.register("main");
    board.main("main");
    let act = |key: &str, minutes: u64, origin: Option<&str>| {
        let request =
            serde_json::json!({"key":key,"actor":"main","command":{"operation":"comment"}});
        board.db.execute(
            "INSERT INTO workspace_requests(key,request,receipt) VALUES(?1,?2,json_object('origin',?3,'recorded_at',strftime('%Y-%m-%dT%H:%M:%fZ','now',?4)))",
            rusqlite::params![key, request.to_string(), origin, format!("-{minutes} minutes")],
        ).unwrap();
        main_state(&board.db).unwrap().0 / 60_000
    };
    assert_eq!(act("judged", 21, None), 21);
    assert_eq!(act("watched", 0, Some("patrol")), 21);
    assert_eq!(act("spoke", 0, None), 0);
}
