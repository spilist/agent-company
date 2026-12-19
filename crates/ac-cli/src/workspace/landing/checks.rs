//! Review snapshots schedule work. They never authorize a merge.
use super::evidence::{decision_view, in_transaction};
use super::stale::{Base, Status, awaiting_of, other_awaiting, relation};
use super::{Result, Work, generated, manual, serial};
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::Value;
use std::{
    cell::{OnceCell, RefCell},
    collections::HashMap,
    path::Path,
};

/// Pre-upgrade reports without a recorded turn retain their journal delivery position.
pub(super) fn prepare_turns(db: &Connection) -> Result<()> {
    for (column, ty) in [
        ("attempts", "INTEGER NOT NULL DEFAULT 0"),
        ("after_sequence", "INTEGER"),
        ("turn", "INTEGER"),
    ] {
        if !db.column_exists(None, "landing_progress", column)? {
            db.execute_batch(&format!(
                "ALTER TABLE landing_progress ADD COLUMN {column} {ty}"
            ))?;
        }
    }
    Ok(())
}

pub(in crate::workspace) fn prepare(db: &Connection) -> Result<()> {
    db.execute_batch("CREATE TABLE IF NOT EXISTS landing_checks(report TEXT PRIMARY KEY, snapshot TEXT NOT NULL) STRICT;
        CREATE TABLE IF NOT EXISTS landing_publication_bindings(report TEXT NOT NULL, base TEXT NOT NULL, head TEXT NOT NULL, parked INTEGER NOT NULL DEFAULT 0, PRIMARY KEY(report,base)) STRICT;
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
    if next["ready"] != true && next["publishing"] != true {
        next = serde_json::json!({});
    }
    next["publishing"] = serde_json::json!(true);
    db.execute(
        "INSERT OR REPLACE INTO landing_checks VALUES(?1,?2)",
        params![work.report, next.to_string()],
    )?;
    Ok(())
}

/// Under the supervisor writer transaction, append behind all known deliveries and claims.
pub(super) fn claim(db: &Connection, work: &Work) -> Result<()> {
    publish(db, work)?;
    let mut check = snapshot(db, work)?;
    check["claim_version"] = serde_json::json!(1);
    db.execute(
        "UPDATE landing_checks SET snapshot=?2 WHERE report=?1",
        params![work.report, check.to_string()],
    )?;
    db.execute(
        "INSERT INTO landing_progress(task,report,status,attempts,after_sequence,turn)
         VALUES(?1,?2,'active',1,(SELECT max(sequence) FROM journal),
                (SELECT coalesce(max(turn),0)+1 FROM landing_progress))
         ON CONFLICT(task) DO UPDATE SET report=excluded.report,status='active',
           after_sequence=excluded.after_sequence, turn=excluded.turn,
           attempts=CASE WHEN landing_progress.report=excluded.report
             THEN landing_progress.attempts+1 ELSE 1 END",
        params![work.task, work.report],
    )?;
    Ok(())
}

/// Persist the exact integration before any publication effect. Existing bindings are immutable.
pub(super) fn bind(db: &Connection, work: &Work, base: &str, head: &str) -> Result<()> {
    let mut check = snapshot(db, work)?;
    if check["publishing"] != true || check["claim_version"] != 1 {
        return Err("Unbound legacy publication needs reconciliation".into());
    }
    let identity = serde_json::json!({"base":base,"head":head});
    if !check["binding"].is_null() && check["binding"] != identity {
        return Err("Publication binding differs; reconcile the previous attempt".into());
    }
    db.execute(
        "INSERT OR IGNORE INTO landing_publication_bindings(report,base,head) VALUES(?1,?2,?3)",
        params![work.report, base, head],
    )?;
    let recorded: String = db.query_row(
        "SELECT head FROM landing_publication_bindings WHERE report=?1 AND base=?2",
        params![work.report, base],
        |row| row.get(0),
    )?;
    if recorded != head {
        return Err("Report and base already bind a different integration".into());
    }
    check["binding"] = identity;
    db.execute(
        "UPDATE landing_checks SET snapshot=?2 WHERE report=?1",
        params![work.report, check.to_string()],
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

/// A binding or a pre-upgrade holder may have produced an external effect.
pub(super) fn yield_if_unstarted(db: &Connection, work: &Work) -> Result<()> {
    let check = snapshot(db, work)?;
    if check["publishing"] != true || (check["claim_version"] == 1 && check["binding"].is_null()) {
        yield_lane(db, work)?;
    }
    Ok(())
}

fn position(db: &Connection, work: &Work) -> Result<(u64, u64)> {
    let (seq, turn): (i64, i64) = db.query_row(
        "SELECT coalesce(p.after_sequence,j.sequence), coalesce(p.turn,0)
         FROM journal j LEFT JOIN landing_progress p ON p.task=?1 AND p.report=j.key
         WHERE j.key=?2",
        params![work.task, work.report],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )?;
    Ok((seq.try_into()?, turn.try_into()?))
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
        let prior = snapshot(db, work)?;
        if check["review_wait"] == true {
            let base = prior["binding"]["base"]
                .as_str()
                .ok_or("Missing publication binding")?;
            let head = prior["binding"]["head"]
                .as_str()
                .ok_or("Missing publication binding")?;
            if check["base"] != base || check["head"] != head || db.execute(
                "UPDATE landing_publication_bindings SET parked=1 WHERE report=?1 AND base=?2 AND head=?3",
                params![work.report, base, head],
            )? != 1 {
                return Err("Review wait does not match its bound publication".into());
            }
        }
        if check["ready"] == true && prior["publishing"] == true {
            for field in ["publishing", "claim_version", "binding"] {
                if !prior[field].is_null() {
                    check[field] = prior[field].clone();
                }
            }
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

#[derive(Default)]
pub(super) struct Pass {
    view: OnceCell<std::result::Result<Value, String>>,
    main: super::notice::Main,
    bases: RefCell<HashMap<String, Base>>,
    /// The candidates' saved checks. Without them every other report is assumed to await.
    parked: OnceCell<Vec<(Work, Value)>>,
    /// Reports awaiting main's choice on the current base, read once and only when needed.
    awaiting: OnceCell<Vec<String>>,
    pub rescan: bool,
    pub reasons: Vec<String>,
}

fn default_rank(check: &Value) -> u64 {
    generated::serial_priority(check["ready"] == true, false, false, false)
}

pub(super) enum Priority {
    Parked(Option<u64>),
    Eligible(u64),
}

impl Pass {
    /// An unreadable fetched main is reported, and the wait is kept.
    fn base(&self, check: &Value) -> Result<Base> {
        let Some(base) = check["base"].as_str().filter(|b| super::oid(b)) else {
            return Ok(Base::Unknown);
        };
        let main = super::notice::fetched(&self.main)?;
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
        if check["review_wait"] == true {
            let receipt = super::external::Receipt {
                evidence: check["review"].clone(),
            };
            let head = check["head"]
                .as_str()
                .filter(|v| super::oid(v))
                .ok_or("Missing review head")?;
            let base = check["base"]
                .as_str()
                .filter(|v| super::oid(v))
                .ok_or("Missing review base")?;
            if !receipt.names_external(head, base) {
                return Err("Unreadable external review receipt".into());
            }
            let (verdict, _) = receipt.verdict(view, &work.task, &work.report);
            let undecided =
                !receipt.internal() && receipt.undecided(view, &work.task, &work.report);
            let choice = manual::installation(
                view,
                &work.task,
                report,
                &check["screens"],
                serial::mode(report).as_deref() == Some("decision"),
                check["head"].as_str().ok_or("Missing review head")?,
            )?;
            let safe_choice = (choice.clear || choice.needs_main) && !choice.open_offer;
            let clear = matches!(verdict.as_str(), "pass" | "blocker") && safe_choice;
            let needs_main = undecided && safe_choice;
            let base = if needs_main {
                self.base(check)?
            } else {
                Base::Unknown
            };
            return Ok(Some(Status {
                clear,
                approved: clear,
                needs_main,
                open_offer: false,
                reviewed: true,
                base,
            }));
        }
        let choice = manual::installation(
            view,
            &work.task,
            report,
            &check["screens"],
            serial::mode(report).as_deref() == Some("decision"),
            check["head"].as_str().ok_or("Missing decision head")?,
        )?;
        // Only a missing main choice needs an ancestry check.
        let base = if !choice.clear && choice.needs_main {
            self.base(check)?
        } else {
            Base::Unknown
        };
        Ok(Some(Status {
            clear: choice.clear,
            approved: choice.approved,
            needs_main: choice.needs_main,
            open_offer: choice.open_offer,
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
                    .filter(|(_, check)| check["ready"] == false || check["review_wait"] == true)
                    .map(|(work, check)| (&work.report, self.status(view, work, check))),
            )
        });
        Some(awaiting)
    }

    /// A parked check may carry the age of its outstanding installation notice.
    pub fn priority(
        &self,
        db: Option<&Connection>,
        root: &Path,
        actor: &str,
        work: &Work,
        check: &Value,
    ) -> Result<Priority> {
        if super::block::parked(check) {
            return Ok(Priority::Parked(None));
        }
        let ordinary = Priority::Eligible(default_rank(check));
        if check["ready"] != false && check["review_wait"] != true {
            return Ok(ordinary);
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
            return Ok(ordinary);
        };
        // Only a stale check that could re-enter needs to know about the others.
        let other = status.base != Base::Moved || other_awaiting(self.awaiting(view), &work.report);
        let parked = status.parked(other);
        if parked
            && check["review_wait"] != true
            && status.reviewed
            && (status.open_offer || status.needs_main && status.base == Base::Current)
            && let Some(db) = db
        {
            return super::notice::tell(db, view, work, check, &self.main, status.needs_main)
                .map(Priority::Parked);
        }
        if parked {
            return Ok(Priority::Parked(None));
        }
        let current = status.clear
            && status.approved
            && super::notice::current(check, view, work, &self.main)?;
        Ok(Priority::Eligible(generated::serial_priority(
            false,
            status.clear,
            status.approved,
            current,
        )))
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
/// resumed, a parked report yields it, and a ready report precedes a current answer.
/// Only a new claim moves a report to the back of its priority group.
pub(super) fn select(
    db: &Connection,
    candidates: &mut Vec<(String, Work)>,
    guarded: bool,
    mut priority: impl FnMut(&Work, &Value) -> Priority,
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
            if (check["ready"] == false || check["review_wait"] == true)
                && matches!(
                    priority(&candidates[position].1, &check),
                    Priority::Parked(_)
                )
            {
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
    let mut youngest = None;
    let mut choice = None;
    let (mut prior_rank, mut prior_seq, mut prior_turn) = (0, 0, 0);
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
        let (parked, rank) = match priority(work, &check) {
            Priority::Eligible(rank) => (false, rank),
            Priority::Parked(age) => {
                youngest = youngest.into_iter().chain(age).min();
                (true, 0)
            }
        };
        let (seq, turn) = position(db, work)?;
        if generated::serial_prefer(
            parked,
            choice.is_none(),
            rank,
            prior_rank,
            generated::serial_earlier(seq, turn, prior_seq, prior_turn),
        ) {
            choice = Some(index);
            (prior_rank, prior_seq, prior_turn) = (rank, seq, turn);
        }
    }
    let Some(index) =
        choice.filter(|_| !youngest.is_some_and(|age| generated::serial_yield(prior_rank, age)))
    else {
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
