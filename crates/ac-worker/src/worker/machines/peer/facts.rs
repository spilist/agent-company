use super::super::retire;
use crate::worker::Result;
use crate::worker::ledger;
use crate::worker::reclaim;
use crate::worker::rotation_generated as rules;
use crate::{
    board,
    journal::{generated::Phase, types::Task},
    threads,
    worker::selection::recovery_basis,
};
use rusqlite::OptionalExtension;
use serde_json::{Value, json};
use std::path::Path;

fn eligible(
    db: &rusqlite::Connection,
    row: &ledger::Reservation,
    task: &Task,
    report: &str,
) -> Result<bool> {
    let Some(basis) = recovery_basis(db, task, &row.name, report)? else {
        return Ok(false);
    };
    let mut expected = json!(basis);
    let field = if task.state.phase == Phase::Waiting {
        "resume_report"
    } else {
        "attempt_basis"
    };
    expected[field] = json!(report);
    if row.expected != expected {
        return Ok(false);
    }
    let threads = threads::outline(db)?;
    if !threads.iter().any(|t| {
        threads::own_task(t) == Some(task.id.as_str())
            && t.session.as_ref() == Some(&row.name)
            && t.hold_seconds == 0
            && i64::try_from(t.generation).ok() == row.generation.checked_add(1)
    }) {
        return Ok(false);
    }
    let questions = threads::conversation::questions(db, &threads, None)?;
    Ok(!board::row::live_question(&threads, &questions, &task.id))
}

/// What `follow` reads about its own worker, served as `/worker-facts?task=TASK` for the session
/// of the presented key only. The same rows `/state` shows, without the rest of the workspace, so
/// the answer includes only the current take and bounded observation evidence.
/// A revoked grant still counts, and an absent task gives false facts, as in `/state`.
fn own_facts(root: &Path, session: &str, task: &str, release: bool) -> Result<Value> {
    let mut db = crate::storage::read_database(&root.join("journal.sqlite3"))?;
    let tx = db.transaction()?;
    let version: u32 = tx.pragma_query_value(None, "user_version", |row| row.get(0))?;
    if version != crate::journal::store::SCHEMA_VERSION {
        return Err("Workspace journal schema does not match this server".into());
    }
    let text = |sql: &str, parameters: &[&str]| -> Result<Option<String>> {
        let parameters = rusqlite::params_from_iter(parameters);
        Ok(tx
            .query_row(sql, parameters, |row| row.get(0))
            .optional()?
            .flatten())
    };
    let target = format!("task:{task}");
    let authority = retire::revoked(&tx, session, task)?;
    let cancelled = retire::cancelled(&tx, root, session, task)?;
    let route = text(
        "SELECT id FROM workspace_threads WHERE session=?1 AND target_key=?2 ORDER BY id=?3 DESC LIMIT 1",
        &[session, &target, task],
    )?;
    let task = retire::task_document(&tx, task)?;
    let registered = text(
        "SELECT document FROM workspace_sessions WHERE id = ?1",
        &[session],
    )?
    .map(|document| serde_json::from_str::<super::super::Session>(&document))
    .transpose()?;
    let mut facts = json!({
        "grant": text("SELECT id FROM workspace_grants WHERE id = ?1", &[&format!("{session}-grant")])?.is_some(),
        "taken": task.as_ref().is_some_and(|t| t.sorties.iter().any(|s| s.owner == session)),
        "reported": retire::reported(task.as_ref(), session),
        "assigned": route.is_some(),
        "routed": authority == Some(false) && task.as_ref().is_some_and(|t| route.as_deref() == Some(t.id.as_str())),
        "phase": task.as_ref().map(|t| &t.state.phase),
        "provider_session": registered.as_ref().map(|s| &s.provider_session),
    });
    if rules::peer_silent(cancelled, authority == Some(true))
        || (facts["reported"] == true && retire::active(&tx, session)?)
    {
        facts["retiring"] = json!(true);
    }
    if facts["routed"] == true
        && facts["taken"] == false
        && facts["reported"] == false
        && facts["retiring"] != true
        && registered.as_ref().is_some_and(|s| s.engine == "opencode")
        && let Some(task) = task.as_ref()
        && let Some(row) = ledger::reservation(root, session)?
        && row.task == task.id
        && row.state == "registered"
        && row.agent.as_deref() == Some("opencode")
        && let Some(report) = row.expected["resume_report"]
            .as_str()
            .or_else(|| row.expected["attempt_basis"].as_str())
    {
        facts["resume"] = json!({"session":session, "resume_report":report, "eligible":eligible(&tx,&row,task,report)?});
    }
    if let (Some(reg), Some(task)) = (registered, task)
        && let Some(take) = task.sorties.iter().find(|s| {
            Some(&s.id) == task.current_sortie.as_ref()
                && s.owner == session
                && task.state.phase == crate::journal::generated::Phase::Running
        })
    {
        facts["sortie"] = json!(take);
        facts["engine"] = json!(reg.engine);
        facts["idle"] = json!(crate::board::episode::Episode::last(
            &tx, &task.id, &take.id
        )?);
        if reg.engine == "opencode" {
            let mut notices = tx.prepare("SELECT id FROM workspace_comments WHERE thread=?1 AND actor=?2 AND id LIKE 'worker-limit-%' ORDER BY sequence DESC LIMIT 2")?;
            facts["comments"] = json!(
                notices
                    .query_map([&task.id, session], |r| Ok(
                        json!({"id":r.get::<_,String>(0)?})
                    ))?
                    .collect::<rusqlite::Result<Vec<_>>>()?
            );
        }
    }
    if release {
        facts["limit_sequence"] = json!(reclaim::limit_sequence(&tx, session)?);
    }
    Ok(facts)
}

pub fn served(
    root: &Path,
    actor: &str,
    task: &str,
    (retirement, release): (bool, bool),
) -> Result<Value> {
    crate::journal::store::validate_key(task)?;
    let facts = own_facts(root, actor, task, release)?;
    // Older peers might type exit into an idle cancelled worker, or
    // release its slot on a missed listing. They still run discovery.
    if facts["retiring"] == true && !retirement {
        let problem = "Update the peer before cleaning up this cancelled worker";
        if let Ok(Some(row)) = ledger::reservation(root, actor) {
            ledger::note(root, &row.host, "refusal", Some(problem), None);
        }
        return Err(problem.into());
    }
    Ok(facts)
}
