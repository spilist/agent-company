//! One landing pass for one report: reserve, observe, publish, record and finalize.
use super::repair::{
    bump, comment, freeze, limit_body, limit_comment, retry_body, review_comment, rounds,
};
use super::{
    Result, Work, checks, serial,
    supervisor::{builtin_scope, task_repository},
};
use crate::{
    journal, storage,
    workspace::{credentials, lifecycle},
};
use rusqlite::{OptionalExtension, params};
use serde_json::{Value, json};
use std::{fs, path::Path};

fn hold_present(root: &Path) -> bool {
    let pending = match serial::checkout() {
        Ok(repo) => {
            let pending = repo.join(super::manual::PENDING);
            pending.try_exists().unwrap_or(true)
                || pending.with_extension("red").try_exists().unwrap_or(true)
        }
        Err(_) => true,
    };
    pending
        || super::publication_pending(root)
        || root
            .join("landing-install.json")
            .try_exists()
            .unwrap_or(true)
}

pub(super) fn step(
    root: &Path,
    provider: &Path,
    key: &Path,
    actor: &str,
    work: &Work,
    serial: bool,
    pass: &mut checks::Pass,
) -> Result<()> {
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
    let mut observed = if serial {
        Value::Null
    } else {
        super::observe(root, provider, work)?
    };
    let tx = journal::store::begin(&mut db)?;
    let current: Option<String> = tx
        .query_row(
            "SELECT document FROM tasks WHERE id=?1",
            [&work.task],
            |r| r.get(0),
        )
        .optional()?;
    let valid = current
        .as_deref()
        .and_then(|doc| serde_json::from_str::<Value>(doc).ok())
        .is_some_and(|t| {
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
    let scope = builtin_scope(&tx, provider)?;
    if scope.as_ref().is_some_and(|slug| {
        current
            .as_deref()
            .and_then(|doc| serde_json::from_str::<Value>(doc).ok())
            .and_then(|task| task_repository(&tx, &task).ok())
            .as_ref()
            != Some(slug)
    }) {
        tx.commit()?;
        return Ok(());
    }
    let reserved: bool = tx.query_row("SELECT EXISTS(SELECT 1 FROM landing_progress WHERE task=?1 AND report=?2 AND status='active')", params![work.task, work.report], |r| r.get(0))?;
    let authenticated =
        credentials::authenticate(root, fs::read_to_string(key)?.trim()).as_deref() == Some(actor);
    let authority = super::super::authority::find(
        &tx,
        actor,
        Some(&format!("task:{}", work.task)),
        super::super::generated::Capability::Manage,
    )?
    .is_some();
    if !valid
        || !authority
        || !reserved
        || !authenticated
        || lifecycle::main_session(&tx)?.as_deref() != Some(actor)
    {
        if serial {
            checks::yield_lane(&tx, work)?;
        }
        tx.commit()?;
        return Ok(());
    }
    let mut check_changed = false;
    let tx = if serial {
        let check = checks::snapshot(&tx, work)?;
        let recorded: Option<(Option<String>, i64)> = tx
            .query_row(
                "SELECT run, max(unixepoch('now') - coalesce(asked, 0), 0) FROM landing_rerun
                 WHERE task=?1 AND report=?2 AND head=?3",
                params![work.task, work.report, work.commit],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        let owner = match checks::reserve(&tx, work, &check) {
            Ok(owner) => owner,
            Err(error) => {
                checks::yield_lane(&tx, work)?;
                tx.commit()?;
                return Err(error);
            }
        };
        tx.commit()?;
        if !owner {
            let parked = match pass.priority(None, root, actor, work, &check) {
                Ok(rank) => matches!(rank, checks::Priority::Parked(_)),
                Err(error) => {
                    release_lane(root, work)?;
                    return Err(error);
                }
            };
            if parked {
                release_lane(root, work)?;
                pass.reasons.push(format!(
                    "Queue integration {} held. {}",
                    check["head"], check["reason"]
                ));
                return Ok(());
            }
        }
        // An unknown outcome must resume this publication on the next pass.
        observed = match serial::advance(
            root,
            actor,
            work,
            &check,
            recorded
                .as_ref()
                .map(|(run, age)| (run.as_deref(), u64::try_from(*age).unwrap_or(0))),
        ) {
            Ok(value) => value,
            Err(error) => {
                let tx = journal::store::begin(&mut db)?;
                super::block::block(&tx, work, &error.to_string())?;
                if !hold_present(root) {
                    super::block::release_fence(&tx, work)?;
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
        let live: bool = tx.query_row("SELECT EXISTS(SELECT 1 FROM tasks WHERE id=?1 AND json_extract(document,'$.latest_report')=?2 AND json_extract(document,'$.state.phase')='reported')", params![work.task,work.report], |r| r.get(0))?;
        if !live || lifecycle::main_session(&tx)?.as_deref() != Some(actor) {
            checks::yield_lane(&tx, work)?;
            tx.commit()?;
            return Ok(());
        }
        check_changed = observed["check"].is_object() && observed["check"] != check;
        checks::record(&tx, work, &observed)?;
        tx
    } else {
        freeze(&tx, root, actor, &observed)?;
        tx
    };
    review_comment(&tx, root, actor, work, &observed)?;
    let fenced: Option<String> = tx
        .query_row(
            "SELECT merged_commit FROM landing_install_fence WHERE task=?1 AND report=?2",
            params![work.task, work.report],
            |r| r.get(0),
        )
        .optional()?;
    let attempted: bool = tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM landing_queue_attempt WHERE task=?1 AND report=?2)",
        params![work.task, work.report],
        |r| r.get(0),
    )?;
    let rerun_seen: bool = tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM landing_rerun WHERE task=?1 AND report=?2 AND head=?3)",
        params![work.task, work.report, work.commit],
        |r| r.get(0),
    )?;
    let rerun_attempted = !super::generated::rerun_allowed(u64::from(rerun_seen));
    let result = if serial {
        observed.clone()
    } else {
        super::pass_observed(
            root,
            provider,
            work,
            fenced.as_deref(),
            attempted,
            rerun_attempted,
            observed.clone(),
        )?
    };
    tx.execute(
        "UPDATE landing_progress SET review_commit=?1, review_receipt=?2 WHERE task=?3 AND report=?4",
        params![result["review_commit"].as_str(), result["review_receipt"].as_str(), work.task, work.report],
    )?;
    let mut rerun_after = None;
    match result["action"].as_str() {
        Some("fence_install") => {
            let commit = result["merged_commit"]
                .as_str()
                .filter(|s| super::oid(s))
                .ok_or("Missing merged revision for install fence")?;
            tx.execute("INSERT INTO landing_install_fence(task,report,merged_commit) VALUES(?1,?2,?3) ON CONFLICT(task) DO UPDATE SET report=excluded.report,merged_commit=excluded.merged_commit", params![work.task, work.report, commit])?;
        }
        Some("rerun") if serial => {
            // Record what is asked before asking, as enqueue and install do: an unknown outcome
            // then waits for the asked attempt to change, and expires rather than repeating.
            let id = result["run_id"].as_str().ok_or("Missing rerun run")?;
            let run = format!("{id}:{}", result["run_attempt"].as_u64().unwrap_or(0));
            tx.execute("INSERT INTO landing_rerun(task,report,head,run,asked) VALUES(?1,?2,?3,?4,unixepoch('now')) ON CONFLICT(task) DO UPDATE SET report=excluded.report,head=excluded.head,run=excluded.run,asked=excluded.asked", params![work.task, work.report, work.commit, run])?;
            rerun_after = Some(id.to_owned());
        }
        Some("rerun") => {
            tx.execute("INSERT INTO landing_rerun(task,report,head) VALUES(?1,?2,?3) ON CONFLICT(task) DO UPDATE SET report=excluded.report,head=excluded.head", params![work.task, work.report, work.commit])?;
        }
        Some("prepare_install") => {
            let merged = result["merged_commit"]
                .as_str()
                .ok_or("Missing merged revision")?
                .to_owned();
            tx.commit()?;
            super::send_prepare(root, provider, work, &merged)?;
            return Ok(());
        }
        Some("reserve_enqueue") => {
            tx.execute("INSERT INTO landing_queue_attempt(task,report) VALUES(?1,?2) ON CONFLICT(task) DO UPDATE SET report=excluded.report", params![work.task, work.report])?;
            tx.commit()?;
            super::send_enqueue(root, provider, work)?;
            return Ok(());
        }
        Some("done") => {
            tx.execute(
                "DELETE FROM landing_queue_attempt WHERE task=?1 AND report=?2",
                params![work.task, work.report],
            )?;
            tx.execute(
                "DELETE FROM landing_install_fence WHERE task=?1 AND report=?2",
                params![work.task, work.report],
            )?;
            tx.execute(
                "DELETE FROM landing_rerun WHERE task=?1 AND report=?2",
                params![work.task, work.report],
            )?;
            tx.execute(
                "UPDATE landing_progress SET status='done' WHERE task=?1 AND report=?2",
                params![work.task, work.report],
            )?;
        }
        Some("retry") => {
            tx.execute(
                "DELETE FROM landing_queue_attempt WHERE task=?1 AND report=?2",
                params![work.task, work.report],
            )?;
            tx.execute(
                "DELETE FROM landing_install_fence WHERE task=?1 AND report=?2",
                params![work.task, work.report],
            )?;
            tx.execute(
                "DELETE FROM landing_rerun WHERE task=?1 AND report=?2",
                params![work.task, work.report],
            )?;
            let mut observed = observed.clone();
            if !serial && rerun_attempted {
                observed["rerun"] = json!("requested");
            }
            retry(&tx, root, actor, work, &observed)?;
        }
        Some("wait")
            if (!serial || !hold_present(root))
                && super::generated::release_fence(
                    result["queue"] == true,
                    result["merged"] == true,
                    super::generated::Action::Wait,
                ) =>
        {
            tx.execute(
                "DELETE FROM landing_install_fence WHERE task=?1 AND report=?2",
                params![work.task, work.report],
            )?;
        }
        _ => (),
    }
    tx.commit()?;
    if let Some(id) = rerun_after
        && let Err(error) = serial::rerun(&id)
    {
        pass.reasons.push(format!(
            "Queue report {} rerun of run {id} not confirmed. {error}",
            work.report
        ));
    }
    if serial {
        let done = result["action"] == "done";
        if done {
            serial::cleanup(root, work)?;
        }
        pass.rescan |= super::generated::serial_rescan(
            check_changed,
            result["captured"].is_string(),
            result["action"] == "fence_install"
                && result["merged_commit"].as_str() != fenced.as_deref(),
            done,
        );
    }
    Ok(())
}

fn release_lane(root: &Path, work: &Work) -> Result<()> {
    let mut db = storage::database(&root.join("journal.sqlite3"))?;
    let tx = journal::store::begin(&mut db)?;
    checks::yield_lane(&tx, work)?;
    tx.commit()?;
    Ok(())
}

pub(super) fn retry(
    tx: &rusqlite::Connection,
    root: &Path,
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
        Some(text) => comment(tx, root, actor, work, text)?,
        // A spent bound stops the automatic resume, not the work: say so, so the handoff can
        // reopen the task for a member instead of leaving it reported without a word.
        None => limit_comment(tx, root, actor, work, limit_body(work, observed))?,
    }
    tx.execute(
        "INSERT INTO landing_progress(task,report,status) VALUES(?1,?2,'retry')
         ON CONFLICT(task) DO UPDATE SET report=excluded.report,status='retry',
         review_commit=NULL,review_receipt=NULL",
        params![work.task, work.report],
    )?;
    Ok(())
}
