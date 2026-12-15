//! A parked integration may need main even after the review request was delivered.
use super::{Result, Work, external::Receipt, manual, repair, serial, supervisor};
use crate::{
    slots::line,
    storage,
    workspace::{conversation, lifecycle, store, types::Thread},
};
use rusqlite::Connection;
use serde_json::{Value, json};
use std::cell::OnceCell;

fn key(work: &Work, check: &Value) -> String {
    let identity = json!([work.task, work.report, check["head"], check["base"]]);
    format!(
        "install-needed-{}",
        storage::digest(identity.to_string().as_bytes())
    )
}

/// Main as the primary checkout last fetched it.
fn main_ref() -> Result<String> {
    let main = line(
        &serial::checkout()?,
        &["rev-parse", "--verify", "refs/remotes/origin/main"],
    )?;
    if !super::oid(&main) {
        return Err("Fetched main is not a commit".into());
    }
    Ok(main)
}

pub(super) type Main = OnceCell<std::result::Result<String, String>>;

pub(super) fn fetched(cache: &Main) -> Result<&str> {
    cache
        .get_or_init(|| main_ref().map_err(|e| e.to_string()))
        .as_deref()
        .map_err(|error| format!("Fetched main unreadable, decision kept waiting. {error}").into())
}

pub(super) fn current(check: &Value, view: &Value, work: &Work, main: &Main) -> Result<bool> {
    let receipt = Receipt {
        evidence: check["review"].clone(),
    };
    Ok(check["ready"] == false
        && check["head"].as_str().is_some_and(super::oid)
        && receipt.verdict(view, &work.task, &work.report).0 == "pass"
        && check["base"].as_str().is_some_and(super::oid)
        && check["base"].as_str() == Some(fetched(main)?))
}

pub(super) fn tell(
    db: &Connection,
    view: &Value,
    work: &Work,
    check: &Value,
    main: &Main,
) -> Result<()> {
    let id = key(work, check);
    if !db
        .prepare("SELECT 1 FROM workspace_comments WHERE id=?1")?
        .exists([&id])?
        && current(check, view, work, main)?
    {
        let text = format!(
            "Installation decision required for {} report {}. Review passed for integration {} on base {}. Check the evidence and record the separate installation choice per docs/Landing.md (Who decides).",
            work.task, work.report, check["head"], check["base"]
        );
        repair::notice(db, work, id, &text)?;
    }
    Ok(())
}

// As for ended duty posts, suppress obsolete notices before reserving delivery.
// Read the questions and comments in the claim transaction, without a recursive show.
pub(in crate::workspace) fn refresh(db: &Connection, threads: &[Thread]) -> Result<()> {
    db.execute_batch(
        "CREATE TEMP TABLE IF NOT EXISTS live_installs(id TEXT PRIMARY KEY) WITHOUT ROWID;
        DELETE FROM live_installs;",
    )?;
    if !serial::enabled() || !db.table_exists(None, "landing_checks")? {
        return Ok(());
    }
    let mut pending = db.prepare(
        "SELECT c.id,t.document,l.snapshot FROM workspace_comments c
        JOIN landing_progress p ON p.task=c.thread AND p.status='active'
        JOIN landing_checks l ON l.report=p.report
        JOIN tasks t ON t.id=p.task AND json_extract(t.document,'$.latest_report')=p.report
        WHERE c.actor='controller' AND c.id GLOB 'install-needed-*'
        AND json_extract(t.document,'$.state.phase')='reported'
        AND NOT EXISTS(SELECT 1 FROM workspace_acknowledgements a
            JOIN workspace_commissions m ON m.session=a.session AND m.role='main' WHERE a.comment=c.id)",
    )?;
    let mut rows = pending.query([])?;
    let mut view = None;
    let base = OnceCell::new();
    while let Some(row) = rows.next()? {
        let id: String = row.get(0)?;
        let task: Value = serde_json::from_str(row.get_ref(1)?.as_str()?)?;
        let Ok(check) = serde_json::from_str::<Value>(row.get_ref(2)?.as_str()?) else {
            continue;
        };
        let Some(report) = task["reports"].as_array().and_then(|r| r.last()) else {
            continue;
        };
        if report["id"] != task["latest_report"]
            || report["outcome"] != "delivered"
            || supervisor::task_repository(db, &task)? != "ac"
            || !serial::eligible(db, report)?
        {
            continue;
        }
        let work: Work = serde_json::from_value(json!({
            "task":task["id"], "report":report["id"], "commit":report["commit"]
        }))?;
        if id != key(&work, &check) {
            continue;
        }
        if view.is_none() {
            let main = lifecycle::main_session(db)?;
            view = Some(
                json!({"questions":conversation::questions(db, threads, main.as_deref())?,
                "comments":store::read_comments(db, threads)?}),
            );
        }
        let view = view.as_ref().unwrap();
        if current(&check, view, &work, &base).unwrap_or(false)
            && manual::installation(
                view,
                &work.task,
                report,
                &check["screens"],
                serial::mode(report).as_deref() == Some("decision"),
                check["head"].as_str().unwrap_or_default(),
            )?
            .needs_main
        {
            db.execute("INSERT INTO live_installs VALUES(?1)", [id])?;
        }
    }
    Ok(())
}
