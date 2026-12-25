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
        CREATE TABLE IF NOT EXISTS landing_publication_bindings(report TEXT NOT NULL, base TEXT NOT NULL, head TEXT NOT NULL, confirmed INTEGER NOT NULL DEFAULT 0, PRIMARY KEY(report,base)) STRICT;
        DELETE FROM landing_checks WHERE report NOT IN (SELECT report FROM landing_progress WHERE status='active');")?;
    Ok(())
}

#[path = "lanes.rs"]
mod lanes;
#[path = "publication.rs"]
mod publication;
pub(super) use lanes::{orphaned, select, single_lane, stop_withdrawn};
pub(super) use publication::*;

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
    Reentry,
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
        if check["reentry"] == true {
            return Ok(Some(Status {
                clear: false,
                approved: false,
                needs_main: true,
                open_offer: false,
                reviewed: true,
                base: Base::Current,
            }));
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
            let reread = undecided
                && super::external::decided(view, &work.task, &work.report)
                    .is_some_and(|at| check["decided"] != at);
            let clear = (reread || matches!(verdict.as_str(), "pass" | "blocker"))
                && safe_choice
                && !(verdict == "pass" && undecided && !choice.clear);
            let needs_main = undecided && !reread && safe_choice;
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
                    .filter(|(_, check)| {
                        check["ready"] == false
                            || check["review_wait"] == true
                            || check["reentry"] == true
                    })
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
        if !status.clear {
            return Ok(Priority::Reentry);
        }
        let current = status.approved && super::notice::current(check, view, work, &self.main)?;
        Ok(Priority::Eligible(generated::serial_priority(
            false,
            true,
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

pub(in crate::workspace) fn load(db: &Connection) -> Result<u64> {
    if !db.table_exists(None, "landing_checks")?
        || !db.table_exists(None, "landing_install_fence")?
    {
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
#[path = "lanes_tests.rs"]
mod lanes_tests;
#[cfg(test)]
#[path = "checks_tests.rs"]
mod tests;
