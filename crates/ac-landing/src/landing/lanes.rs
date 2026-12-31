use super::{
    Result, Work,
    checks::{
        Pass, Priority, bound, claim, confirm, default_rank, publish, reenter, snapshot,
        stale_unresolved, unresolved, yield_lane,
    },
    generated,
    github::GitHub,
    github_publish::{self, REPO, ours},
    manual, rerun, stale,
};
use rusqlite::{Connection, params};
use serde_json::Value;
use std::path::Path;

pub(super) fn single_lane() -> Result<bool> {
    match std::env::var("AC_LANDING_LANES").as_deref() {
        Err(std::env::VarError::NotPresent) | Ok("2") => Ok(false),
        Ok("1") => Ok(true),
        _ => Err("Set AC_LANDING_LANES to 1 or 2".into()),
    }
}

pub(super) fn orphaned(
    db: &Connection,
    prior: &Work,
    candidates: &mut Vec<(String, Work)>,
    withdrawn: &mut Vec<(Work, Value)>,
) -> Result<bool> {
    if !db.table_exists(None, "landing_checks")? {
        return Ok(false);
    }
    let check = snapshot(db, prior)?;
    if !unresolved(&check) {
        return Ok(false);
    }
    candidates.retain(|(_, work)| work.task != prior.task);
    if check["claim_version"] == 1 {
        withdrawn.push((prior.clone(), check["binding"].clone()));
    }
    Ok(true)
}

fn withdraw(
    db: &Connection,
    store: &Path,
    gh: &GitHub,
    work: &Work,
    binding: &Value,
) -> Result<()> {
    let (base, head) = bound(binding)?;
    let identity = github_publish::identity(&work.report, base);
    let repo = super::checkout::primary()?;
    let found = github_publish::lookup(REPO, &identity, head, &repo, gh.executable);
    let runless = match found {
        Err(error) if error.is::<github_publish::ClosedUnmerged>() => true,
        found => match found? {
            Some(pr) => {
                confirm(db, work, base, head, None)?;
                github_publish::confirm_observed(store, REPO, &identity, head, &pr)?;
                let age: Option<i64> = db.query_row(
                    "SELECT unixepoch('now')-unixepoch(?1)",
                    [pr["created_at"].as_str()],
                    |row| row.get(0),
                )?;
                age.and_then(|age| u64::try_from(age).ok())
                    .is_some_and(|age| !generated::rerun_waits(0, 0, age))
            }
            None if !stale_unresolved(db, work)? => {
                return Err("Its confirmed PR is not listed".into());
            }
            None => {
                let asked = github_publish::creation_age(store, &identity)?;
                if asked.is_some_and(|age| generated::rerun_waits(0, 0, age)) {
                    return Err("Its requested PR is not listed yet".into());
                }
                return Ok(());
            }
        },
    };
    match manual::stop(gh, &stale::branch(&work.report, base)?, head)? {
        manual::Stop::Unlisted if runless => Ok(()),
        manual::Stop::Unlisted => Err("Its Verify run is not listed yet".into()),
        manual::Stop::Ended(run) if rerun::withdrawn(db, work, &run)? => {
            Err("Its requested rerun is not listed yet".into())
        }
        manual::Stop::Ended(_) | manual::Stop::Cancelled => Ok(()),
    }
}

pub(super) fn stop_withdrawn(
    db: &Connection,
    store: &Path,
    withdrawn: Vec<(Work, Value)>,
    pass: &mut Pass,
) -> Result<()> {
    let gh = ours();
    for (work, binding) in withdrawn {
        if let Err(error) = withdraw(db, store, &gh, &work, &binding) {
            pass.reasons
                .push(format!("Withdrawn report {} held. {error}", work.report));
            continue;
        }
        db.execute(
            "DELETE FROM landing_progress WHERE task=?1 AND report=?2 AND status='active'",
            params![work.task, work.report],
        )?;
        pass.rescan = true;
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

struct Waiting {
    rank: u64,
    reentry: bool,
    position: (u64, u64),
    item: (String, Work),
}

pub(super) fn select(
    db: &Connection,
    candidates: &mut Vec<(String, Work)>,
    guarded: bool,
    single: bool,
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
             WHERE CASE WHEN json_valid(c.snapshot) THEN json_type(c.snapshot,'$.publishing')='true' ELSE 0 END
             ORDER BY json_type(c.snapshot,'$.ready') IS NOT 'true', p.after_sequence, p.turn",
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
    if holders.len() > 2 {
        return Err("Reconcile extra publication lanes before starting the ac queue".into());
    }
    let mut lanes = Vec::new();
    let mut held = 0;
    let mut reentering = false;
    for (task, report) in holders {
        if let Some(position) = candidates
            .iter()
            .position(|(_, work)| work.report == report)
        {
            let check = snapshot(db, &candidates[position].1)?;
            if !unresolved(&check)
                && (check["ready"] == false || check["review_wait"] == true)
                && matches!(
                    priority(&candidates[position].1, &check),
                    Priority::Parked(_)
                )
            {
                yield_lane(db, &candidates[position].1)?;
            } else {
                reentering |= check["reentry"] == true;
                held += 1;
                lanes.push(candidates.remove(position));
            }
        } else {
            let missing = Work {
                task,
                report,
                commit: String::new(),
            };
            if guarded {
                return Err(
                    "Reconcile the recorded publication lane before starting the ac queue".into(),
                );
            }
            if unresolved(&snapshot(db, &missing)?) {
                held += 1;
                holds.push(format!(
                    "Withdrawn report {} keeps its publication lane until it is reconciled",
                    missing.report
                ));
            } else {
                yield_lane(db, &missing)?;
            }
        }
    }
    if !generated::serial_room(single, false, false, held) {
        *candidates = lanes;
        return Ok(holds);
    }
    let mut youngest = None;
    let mut waiting = Vec::new();
    for item in candidates.drain(..) {
        let work = &item.1;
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
        let (rank, reentry) = match priority(work, &check) {
            Priority::Eligible(rank) => (rank, false),
            Priority::Reentry => (default_rank(&check), true),
            Priority::Parked(age) => {
                youngest = youngest.into_iter().chain(age).min();
                continue;
            }
        };
        waiting.push(Waiting {
            rank,
            reentry,
            position: position(db, work)?,
            item,
        });
    }
    loop {
        let mut choice: Option<usize> = None;
        for (index, next) in waiting.iter().enumerate() {
            let prior = choice.map(|c| &waiting[c]);
            let (rank, (seq, turn)) = prior.map_or((0, (0, 0)), |p| (p.rank, p.position));
            if generated::serial_prefer(
                !generated::serial_room(single, next.reentry, reentering, held),
                prior.is_none(),
                next.rank,
                rank,
                generated::serial_earlier(next.position.0, next.position.1, seq, turn),
            ) {
                choice = Some(index);
            }
        }
        let Some(index) = choice.filter(|c| {
            !youngest.is_some_and(|age| generated::serial_yield(waiting[*c].rank, age))
        }) else {
            break;
        };
        let chosen = waiting.remove(index);
        claim(db, &chosen.item.1)?;
        if chosen.reentry {
            reenter(db, &chosen.item.1)?;
            reentering = true;
        }
        held += 1;
        lanes.push(chosen.item);
    }
    *candidates = lanes;
    Ok(holds)
}
