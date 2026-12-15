//! Review snapshots schedule work. They never authorize a merge.
use super::stale::{Base, Status, awaiting_of, other_awaiting, relation};
use super::{Result, Work, generated, manual, serial};
use crate::{
    storage,
    workspace::{conversation, lifecycle, store, threads},
};
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::Value;
use std::{
    cell::{OnceCell, RefCell},
    collections::HashMap,
    path::Path,
};

pub(in crate::workspace) fn prepare(db: &Connection) -> Result<()> {
    db.execute_batch("CREATE TABLE IF NOT EXISTS landing_checks(report TEXT PRIMARY KEY, snapshot TEXT NOT NULL) STRICT;
        DELETE FROM landing_checks WHERE report NOT IN (SELECT report FROM landing_progress WHERE status='active');")?;
    Ok(())
}

pub(super) fn snapshot(db: &Connection, work: &Work) -> Result<Value> {
    let row: Option<String> = db
        .query_row(
            "SELECT snapshot FROM landing_checks WHERE report=?1",
            [&work.report],
            |r| r.get(0),
        )
        .optional()?;
    Ok(row
        .map(|s| serde_json::from_str(&s).map(Value::Object))
        .transpose()?
        .unwrap_or_default())
}

/// The recorded publication lane. A ready check is kept for final validation; an older decision
/// check is dropped because the answer is being checked against a new integration.
pub(super) fn publish(db: &Connection, work: &Work) -> Result<()> {
    let mut next = snapshot(db, work)?;
    if next["ready"] != true {
        next = serde_json::json!({});
    }
    next["publishing"] = serde_json::json!(true);
    db.execute(
        "INSERT OR REPLACE INTO landing_checks VALUES(?1,?2)",
        params![work.report, next.to_string()],
    )?;
    Ok(())
}

/// A claim is a real publication attempt, so rotation counts claims, never elapsed passes.
pub(super) fn claim(db: &Connection, work: &Work) -> Result<()> {
    publish(db, work)?;
    // A delivered report starts its own count; repeated claims of the same report rotate it.
    db.execute(
        "INSERT INTO landing_progress(task,report,status,attempts) VALUES(?1,?2,'active',1)
         ON CONFLICT(task) DO UPDATE SET report=excluded.report,status='active',
           attempts=CASE WHEN landing_progress.report=excluded.report
             THEN landing_progress.attempts+1 ELSE 1 END",
        params![work.task, work.report],
    )?;
    Ok(())
}

/// A failed final check invalidates its readiness. Only a parked decision still
/// needs the previous head. A pending merge has its own durable fence.
pub(super) fn yield_lane(db: &Connection, work: &Work) -> Result<()> {
    db.execute(
        "DELETE FROM landing_checks WHERE report=?1 AND json_type(snapshot,'$.ready') IS NOT 'false'",
        [&work.report],
    )?;
    db.execute(
        "UPDATE landing_checks SET snapshot=json_remove(snapshot,'$.publishing')
         WHERE report=?1 AND json_type(snapshot,'$.publishing') IS NOT NULL",
        [&work.report],
    )?;
    Ok(())
}

fn attempts(db: &Connection, work: &Work) -> Result<u64> {
    let count: Option<i64> = db
        .query_row(
            "SELECT attempts FROM landing_progress WHERE task=?1 AND report=?2",
            params![work.task, work.report],
            |r| r.get(0),
        )
        .optional()?;
    Ok(count.unwrap_or(0).max(0) as u64)
}

pub(super) fn reserve(tx: &Connection, work: &Work, check: &Value) -> Result<bool> {
    let owner: bool = tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM landing_install_fence WHERE task=?1 AND report=?2)",
        params![work.task, work.report],
        |r| r.get(0),
    )?;
    if check["ready"] == true && !owner {
        if tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM landing_install_fence)",
            [],
            |r| r.get::<_, bool>(0),
        )? {
            return Err("Another merge owns the installation fence".into());
        }
        tx.execute(
            "INSERT INTO landing_install_fence(task,report,merged_commit) VALUES(?1,?2,?3)",
            params![work.task, work.report, work.commit],
        )?;
    }
    Ok(owner)
}

pub(super) fn record(db: &Connection, work: &Work, facts: &Value) -> Result<()> {
    if facts["action"] == "done" {
        // Main advanced. An outstanding question still refers to the original head.
        db.execute(
            "DELETE FROM landing_checks WHERE CASE WHEN json_valid(snapshot) THEN json_type(snapshot,'$.ready')='true' OR json_type(snapshot,'$.publishing')='true' ELSE 0 END",
            [],
        )?;
    }
    if facts["check"].is_object() {
        let mut check = facts["check"].clone();
        // Final validation keeps the lane through merge and installation. A parked decision
        // check has no lane and waits for its own answer.
        if check["ready"] == true && snapshot(db, work)?["publishing"] == true {
            check["publishing"] = serde_json::json!(true);
        }
        db.execute(
            "INSERT OR REPLACE INTO landing_checks VALUES(?1,?2)",
            params![work.report, check.to_string()],
        )?;
    } else if generated::serial_release(
        facts["action"] == "retry" || facts["action"] == "done",
        facts["terminal_hold"] == true,
        facts["ci"] == "pending" || facts["queue"] == true || facts["flight"] == true,
    ) {
        // A failed observation is not evidence that the current attempt has stopped.
        yield_lane(db, work)?;
    }
    Ok(())
}

// Reuse the selecting transaction when present; merge and install checks open a fresh
// snapshot. Inside the tick it also sees the tick's own uncommitted landing rows, which
// no decision input reads.
pub(super) fn decision_view(root: &Path, actor: &str) -> Result<Value> {
    let mut db = storage::read_database(&root.join("journal.sqlite3"))?;
    let tx = db.transaction()?;
    in_transaction(&tx, root, actor)
}

/// The external review verdict reads only the task's own conversation.
pub(super) fn task_comments(root: &Path, task: &str) -> Result<Value> {
    let mut db = storage::read_database(&root.join("journal.sqlite3"))?;
    let tx = db.transaction()?;
    store::schema(&tx)?;
    Ok(serde_json::json!({"comments": store::comments_for(&tx, &[task])?}))
}

fn in_transaction(db: &Connection, root: &Path, actor: &str) -> Result<Value> {
    store::schema(db)?;
    let mut threads = threads::all(db)?;
    // A question in another conversation can still hold this report. Answers,
    // later commander comments and review records are read on the task itself.
    let questions = conversation::questions(db, &threads, Some(actor))?;
    let journal = store::read_journal(db, root)?;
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
        "main_brief": {"main_session": lifecycle::main_session(db)?},
        "journal": {"tasks": journal.tasks, "missions": journal.missions},
        "threads": threads, "questions": questions,
        "comments": store::read_comments(db, &reported)?,
    }))
}

#[derive(Default)]
pub(super) struct Pass {
    view: OnceCell<std::result::Result<Value, String>>,
    main: OnceCell<std::result::Result<String, String>>,
    bases: RefCell<HashMap<String, Base>>,
    /// The candidates' saved checks. Without them every other report is assumed to await.
    parked: OnceCell<Vec<(Work, Value)>>,
    /// Reports awaiting main's choice on the current base, read once and only when needed.
    awaiting: OnceCell<Vec<String>>,
    pub reasons: Vec<String>,
}

impl Pass {
    /// An unreadable fetched main is reported, and the wait is kept.
    fn base(&self, check: &Value) -> Result<Base> {
        let Some(base) = check["base"].as_str().filter(|b| super::oid(b)) else {
            return Ok(Base::Unknown);
        };
        let main = self
            .main
            .get_or_init(|| super::notice::main_ref().map_err(|e| e.to_string()))
            .as_ref()
            .map_err(|error| format!("Fetched main unreadable, decision kept waiting. {error}"))?;
        if base == main {
            return Ok(Base::Current);
        }
        let mut bases = self.bases.borrow_mut();
        if let Some(known) = bases.get(base) {
            return Ok(*known);
        }
        let known = relation(&serial::checkout()?, base, main);
        bases.insert(base.to_owned(), known);
        Ok(known)
    }

    /// None when the check no longer belongs to the task's latest report.
    fn status(&self, view: &Value, work: &Work, check: &Value) -> Result<Option<Status>> {
        let report = manual::report(view, &work.task)?;
        if report["id"] != work.report {
            return Ok(None);
        }
        let choice = manual::installation(
            view,
            &work.task,
            report,
            &check["screens"],
            serial::mode(report).as_deref() == Some("decision"),
            check["head"].as_str().ok_or("Missing decision head")?,
        )?;
        // Only a missing main choice can depend on the base; nothing else reads main.
        let base = if !choice.clear && choice.needs_main {
            self.base(check)?
        } else {
            Base::Unknown
        };
        Ok(Some(Status {
            clear: choice.clear,
            needs_main: choice.needs_main,
            reviewed: check.get("review").is_some(),
            base,
        }))
    }

    /// Keep the candidates' saved checks so the first stale check can bound re-entry.
    pub fn survey(&self, parked: Vec<(Work, Value)>) {
        let _ = self.parked.set(parked);
    }

    /// Reports awaiting main's choice on the current base. A check that cannot be read counts as
    /// awaiting, so an unknown never lets a second report re-enter.
    fn awaiting(&self, view: &Value) -> Option<&[String]> {
        let parked = self.parked.get()?;
        let awaiting = self.awaiting.get_or_init(|| {
            awaiting_of(
                parked
                    .iter()
                    .filter(|(_, check)| check["ready"] == false)
                    .map(|(work, check)| (&work.report, self.status(view, work, check))),
            )
        });
        Some(awaiting)
    }

    pub fn waiting(
        &self,
        db: Option<&Connection>,
        root: &Path,
        actor: &str,
        work: &Work,
        check: &Value,
    ) -> Result<bool> {
        if check["ready"] != false {
            return Ok(false);
        }
        let view = self
            .view
            .get_or_init(|| {
                match db {
                    Some(db) => in_transaction(db, root, actor),
                    None => decision_view(root, actor),
                }
                .map_err(|error| error.to_string())
            })
            .as_ref()
            .map_err(String::as_str)?;
        let Some(status) = self.status(view, work, check)? else {
            return Ok(false);
        };
        // Only a stale check that could re-enter needs to know about the others.
        let other = status.base != Base::Moved || other_awaiting(self.awaiting(view), &work.report);
        let parked = status.parked(other);
        if parked
            && status.needs_main
            && status.reviewed
            && status.base == Base::Current
            && let Some(db) = db
        {
            super::notice::tell(db, view, work, check)?;
        }
        Ok(parked)
    }
}

// Both versions fsync the Git hold before sending a merge. Only a pre-merge
// sentinel without either filesystem reservation can return to preflight.
pub(super) fn recover(
    db: &Connection,
    candidates: &[(String, Work)],
    pending: bool,
    installing: bool,
) -> Result<()> {
    let mut rows = db.prepare("SELECT task,report,merged_commit FROM landing_install_fence")?;
    let owners = rows
        .query_map([], |r| {
            Ok(Work {
                task: r.get(0)?,
                report: r.get(1)?,
                commit: r.get(2)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    match owners.as_slice() {
        [] if !pending && !installing => Ok(()),
        [_] if pending => Ok(()),
        [owner]
            if !installing
                && candidates.iter().any(|(_, work)| {
                    work.task == owner.task
                        && work.report == owner.report
                        && work.commit == owner.commit
                }) =>
        {
            db.execute(
                "DELETE FROM landing_install_fence WHERE task=?1 AND report=?2",
                params![owner.task, owner.report],
            )?;
            Ok(())
        }
        _ => Err(
            "Reconcile the merge hold, installation and database fence before continuing".into(),
        ),
    }
}

/// Choose the one report that may publish next.
///
/// A fence owner keeps its lane through installation. Otherwise the recorded publication lane is
/// resumed, a parked report yields it, and a ready report is chosen before a first attempt. Every
/// other candidate waits for its turn, ordered by attempts and then delivery time, so a report
/// that cannot progress does not starve later ones.
pub(super) fn select(
    db: &Connection,
    candidates: &mut Vec<(String, Work)>,
    guarded: bool,
    mut parked: impl FnMut(&Work, &Value) -> bool,
) -> Result<Vec<String>> {
    let mut holds = Vec::new();
    let owners: Vec<(String, String)> = {
        let mut query = db.prepare("SELECT task, report FROM landing_install_fence")?;
        query
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?
    };
    if let Some((task, report)) = owners.first() {
        candidates.retain(|(_, work)| {
            generated::serial_turn(
                &work.task == task && &work.report == report,
                owners.len() as u64,
            )
        });
        if candidates.len() != 1 {
            return Err(
                "Reconcile outstanding landing reservations before starting the ac queue".into(),
            );
        }
        publish(db, &candidates[0].1)?;
        return Ok(holds);
    }
    let holders: Vec<(String, String)> = {
        let mut query = db.prepare(
            "SELECT p.task, c.report FROM landing_checks c
             LEFT JOIN landing_progress p ON p.report=c.report
             WHERE CASE WHEN json_valid(c.snapshot) THEN json_type(c.snapshot,'$.publishing')='true' ELSE 0 END",
        )?;
        query
            .query_map([], |r| {
                Ok((
                    r.get::<_, Option<String>>(0)?.unwrap_or_default(),
                    r.get(1)?,
                ))
            })?
            .collect::<rusqlite::Result<_>>()?
    };
    if holders.len() > 1 {
        return Err("Reconcile multiple publication lanes before starting the ac queue".into());
    }
    if let Some((task, report)) = holders.first() {
        if let Some(position) = candidates
            .iter()
            .position(|(_, work)| &work.report == report)
        {
            let check = snapshot(db, &candidates[position].1)?;
            if check["ready"] == false && parked(&candidates[position].1, &check) {
                yield_lane(db, &candidates[position].1)?;
            } else {
                let chosen = candidates.remove(position);
                candidates.clear();
                candidates.push(chosen);
                return Ok(holds);
            }
        } else if guarded {
            return Err(
                "Reconcile the recorded publication lane before starting the ac queue".into(),
            );
        } else {
            yield_lane(
                db,
                &Work {
                    task: task.clone(),
                    report: report.clone(),
                    commit: String::new(),
                },
            )?;
        }
    }
    let mut choice = None;
    let (mut prior_ready, mut prior_attempts) = (false, 0);
    for (index, (_, work)) in candidates.iter().enumerate() {
        // Only a candidate's own decode error is local. Storage failures and the
        // fenced owner above must still stop publication.
        let check = match snapshot(db, work) {
            Ok(check) => check,
            Err(error) if error.is::<serde_json::Error>() => {
                holds.push(format!(
                    "Queue report {} held. Unreadable saved check. {error}",
                    work.report
                ));
                continue;
            }
            Err(error) => return Err(error),
        };
        let waiting = check["ready"] == false && parked(work, &check);
        let ready = check["ready"] == true;
        let count = attempts(db, work)?;
        if generated::serial_prefer(
            waiting,
            choice.is_none(),
            ready,
            prior_ready,
            count,
            prior_attempts,
        ) {
            choice = Some(index);
            (prior_ready, prior_attempts) = (ready, count);
        }
    }
    let Some(index) = choice else {
        candidates.clear();
        return Ok(holds);
    };
    let chosen = candidates.remove(index);
    candidates.clear();
    claim(db, &chosen.1)?;
    candidates.push(chosen);
    Ok(holds)
}

pub(in crate::workspace) fn load(db: &Connection) -> Result<u64> {
    if !db.table_exists(None, "landing_checks")? {
        return Ok(0);
    }
    let mut rows = db.prepare("SELECT p.status='active', CASE WHEN json_valid(c.snapshot) THEN json_type(c.snapshot,'$.ready') IS 'true' ELSE 0 END, f.report IS NOT NULL
        FROM landing_progress p JOIN tasks t ON t.id=p.task AND p.status='active'
        LEFT JOIN landing_checks c ON c.report=p.report
        LEFT JOIN landing_install_fence f ON f.report=p.report AND f.task=p.task
        WHERE json_extract(t.document,'$.state.phase')='reported' AND json_extract(t.document,'$.latest_report')=p.report")?;
    let mut count = 0;
    for row in rows.query_map([], |r| {
        Ok(generated::serial_load(r.get(0)?, r.get(1)?, r.get(2)?))
    })? {
        count += u64::from(row?);
    }
    Ok(count)
}

#[cfg(test)]
#[path = "checks_tests.rs"]
mod tests;
