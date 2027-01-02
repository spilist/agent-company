//! One landing pass for one report: reserve, observe, publish, record and finalize.
use super::block::{block, release_fence};
use super::repair::{
    bump, comment, install_notices, limit_body, limit_comment, retry_body, review_comment, rounds,
};
use super::{Application, Result, Work, checkout, checks, queue, serial};
use crate::{credentials, journal, lifecycle, repositories, storage};
use rusqlite::{OptionalExtension, params};
use serde_json::Value;
use std::path::Path;

pub(super) fn merging(root: &Path) -> bool {
    let pending = match checkout::primary() {
        Ok(repo) => {
            let pending = repo.join(checkout::PENDING);
            pending.try_exists().unwrap_or(true)
                || pending.with_extension("red").try_exists().unwrap_or(true)
        }
        Err(_) => true,
    };
    pending
        || super::installer::reserved(root)
            .try_exists()
            .unwrap_or(true)
}

pub(super) fn step(
    app: Application,
    token: &str,
    actor: &str,
    work: &Work,
    pass: &mut checks::Pass,
) -> Result<()> {
    let root = app.root;
    let mut db = storage::database(&root.join("journal.sqlite3"))?;
    {
        let tx = journal::store::begin(&mut db)?;
        tx.execute(
            "INSERT INTO landing_progress(task,report,status) VALUES(?1,?2,'active')
             ON CONFLICT(task) DO UPDATE SET report=excluded.report,status='active',
             attempts=0,after_sequence=NULL,turn=NULL WHERE landing_progress.report<>excluded.report",
            params![work.task, work.report],
        )?;
        tx.commit()?;
    }
    let tx = journal::store::begin(&mut db)?;
    let current: Option<String> = tx
        .query_row(
            "SELECT document FROM tasks WHERE id=?1",
            [&work.task],
            |r| r.get(0),
        )
        .optional()?;
    let current = current.and_then(|doc| serde_json::from_str::<Value>(&doc).ok());
    let valid = current.as_ref().is_some_and(|t| {
        t["state"]["phase"] == "reported"
            && t["latest_report"] == work.report
            && t["reports"].as_array().is_some_and(|rs| {
                rs.iter().any(|r| {
                    r["id"] == work.report
                        && r["commit"] == work.commit
                        && r["outcome"] == "delivered"
                })
            })
    });
    let scope = queue::scope(&tx)?;
    if current
        .and_then(|task| repositories::task_repository(&tx, &task).ok())
        .as_ref()
        != Some(&scope.slug)
    {
        tx.commit()?;
        return Ok(());
    }
    let reserved: bool = tx.query_row("SELECT EXISTS(SELECT 1 FROM landing_progress WHERE task=?1 AND report=?2 AND status='active')", params![work.task, work.report], |r| r.get(0))?;
    let authenticated = credentials::authenticate(root, token)?.as_deref() == Some(actor);
    let authority = queue::manages(&tx, actor, &work.task)?;
    if !valid || !authority || !reserved || !authenticated || !lifecycle::officer_is(&tx, actor)? {
        checks::yield_if_unstarted(&tx, work)?;
        tx.commit()?;
        return Ok(());
    }
    let check = checks::snapshot(&tx, work)?;
    let recorded = super::rerun::recorded(&tx, work)?;
    let owner = match checks::reserve(&tx, work, &check) {
        Ok(owner) => owner,
        Err(error) => {
            checks::yield_if_unstarted(&tx, work)?;
            tx.commit()?;
            return Err(error);
        }
    };
    tx.commit()?;
    if !owner {
        let parked = match pass.priority(None, root, actor, work, &check) {
            Ok(rank) => matches!(rank, checks::Priority::Parked(_)),
            Err(error) => {
                release_unstarted(root, work)?;
                return Err(error);
            }
        };
        if parked {
            release_unstarted(root, work)?;
            pass.reasons.push(format!(
                "Queue integration {} held. {}",
                check["head"], check["reason"]
            ));
            return Ok(());
        }
    }
    // An unknown outcome must resume this publication on the next pass.
    let observed = match serial::advance(
        app,
        actor,
        token,
        work,
        &check,
        recorded.as_ref().map(|(run, age)| (run.as_deref(), *age)),
    ) {
        Ok(value) => value,
        Err(error) => {
            let tx = journal::store::begin(&mut db)?;
            let current = checks::snapshot(&tx, work)?;
            if current["binding"].is_null() && current["claim_version"] == 1 {
                block(&tx, work, &error.to_string())?;
            }
            if !merging(root) {
                release_fence(&tx, work)?;
            }
            tx.commit()?;
            return Err(error);
        }
    };
    if let Some(reason) = observed["hold_reason"].as_str() {
        pass.reasons.push(reason.to_owned());
    }
    let tx = journal::store::begin(&mut db)?;
    // Preflight has no fence. Discard observations if the report or main changed.
    if !checks::authorized(&tx, root, actor, token, work)? {
        checks::yield_if_unstarted(&tx, work)?;
        tx.commit()?;
        return Ok(());
    }
    let check_changed = observed["check"].is_object() && observed["check"] != check;
    checks::record(&tx, work, &observed)?;
    review_comment(&tx, app, actor, work, &observed)?;
    let fenced = super::block::fenced(&tx, work)?;
    install_notices(&tx, work, &observed)?;
    tx.execute(
        "UPDATE landing_progress SET review_commit=?1, review_receipt=?2 WHERE task=?3 AND report=?4",
        params![observed["review_commit"].as_str(), observed["review_receipt"].as_str(), work.task, work.report],
    )?;
    let mut rerun_after = None;
    match observed["action"].as_str() {
        Some("fence_install") => {
            let commit = observed["merged_commit"]
                .as_str()
                .filter(|s| super::oid(s))
                .ok_or("Missing merged revision for install fence")?;
            tx.execute("INSERT INTO landing_install_fence(task,report,merged_commit) VALUES(?1,?2,?3) ON CONFLICT(task) DO UPDATE SET report=excluded.report,merged_commit=excluded.merged_commit", params![work.task, work.report, commit])?;
        }
        Some("rerun") => {
            rerun_after = super::rerun::record(&tx, work, &observed)?;
        }
        Some("done") => {
            release_fence(&tx, work)?;
            tx.execute(
                "UPDATE landing_progress SET status='done' WHERE task=?1 AND report=?2",
                params![work.task, work.report],
            )?;
        }
        Some("retry") => {
            release_fence(&tx, work)?;
            retry(&tx, app, actor, work, &observed)?;
        }
        Some("wait")
            if !merging(root)
                && super::generated::release_fence(
                    observed["queue"] == true,
                    observed["merged"] == true,
                    super::generated::Action::Wait,
                ) =>
        {
            release_fence(&tx, work)?;
        }
        _ => (),
    }
    tx.commit()?;
    if let Some(id) = rerun_after
        && let Err(error) = super::rerun::request(&id)
    {
        pass.reasons.push(format!(
            "Queue report {} rerun of run {id} not confirmed. {error}",
            work.report
        ));
    }
    let done = observed["action"] == "done";
    if done {
        serial::cleanup(root, work)?;
    }
    pass.rescan |= super::generated::serial_rescan(
        check_changed,
        observed["captured"].is_string(),
        observed["action"] == "fence_install"
            && observed["merged_commit"].as_str() != fenced.as_deref(),
        done,
    );
    Ok(())
}

fn release_unstarted(root: &Path, work: &Work) -> Result<()> {
    let mut db = storage::database(&root.join("journal.sqlite3"))?;
    let tx = journal::store::begin(&mut db)?;
    checks::yield_if_unstarted(&tx, work)?;
    tx.commit()?;
    Ok(())
}

pub(super) fn retry(
    tx: &rusqlite::Connection,
    app: Application,
    actor: &str,
    work: &Work,
    observed: &Value,
) -> Result<()> {
    let before_conflict = rounds(tx, "landing_conflict_rounds", &work.task)?;
    let before_review = rounds(tx, "landing_review_rounds", &work.task)?;
    let mut body = None;
    if observed["conflict"] == true {
        if super::generated::conflict_resume_allowed(before_conflict) {
            let n = bump(tx, "landing_conflict_rounds", &work.task)?;
            body = Some(retry_body(work, observed, n, before_review));
        }
    } else if observed["review"] == "blocker" {
        if super::generated::review_allowed(before_review) {
            let n = bump(tx, "landing_review_rounds", &work.task)?;
            body = Some(retry_body(work, observed, before_conflict, n));
        }
    } else {
        body = Some(retry_body(work, observed, before_conflict, before_review));
    }
    match body {
        Some(text) => comment(tx, app, actor, work, text)?,
        None => limit_comment(tx, app, actor, work, limit_body(work, observed))?,
    }
    tx.execute(
        "INSERT INTO landing_progress(task,report,status) VALUES(?1,?2,'retry')
         ON CONFLICT(task) DO UPDATE SET report=excluded.report,status='retry',
         review_commit=NULL,review_receipt=NULL",
        params![work.task, work.report],
    )?;
    Ok(())
}
