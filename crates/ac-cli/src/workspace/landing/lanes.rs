//! The publication lanes: how many, who holds one, and who gets a free one.
use super::*;
use crate::workspace::landing::github::GitHub;

/// Two publication lanes unless the operator asks for one, for example before a downgrade.
pub(in crate::workspace::landing) fn single_lane() -> Result<bool> {
    match std::env::var("AC_LANDING_LANES").as_deref() {
        Err(std::env::VarError::NotPresent) | Ok("2") => Ok(false),
        Ok("1") => Ok(true),
        _ => Err("Set AC_LANDING_LANES to 1 or 2".into()),
    }
}

/// Free the lane of each withdrawn report with a confirmed integration once its checks are
/// stopped. Without a listed run there is nothing to stop.
pub(in crate::workspace::landing) fn stop_withdrawn(
    db: &Connection,
    withdrawn: Vec<(Work, Value)>,
    pass: &mut Pass,
) -> Result<()> {
    let gh = GitHub {
        repository: manual::REPO,
        executable: Path::new("gh"),
    };
    for (work, head) in withdrawn {
        let stopped = head
            .as_str()
            .ok_or_else(|| "Missing publication binding".into())
            .and_then(|head| manual::stopped(&gh, None, head));
        if let Err(error) = stopped {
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

struct Waiting {
    rank: u64,
    reentry: bool,
    position: (u64, u64),
    item: (String, Work),
}

/// Choose the reports that may publish now.
///
/// A fence owner proceeds alone through installation. Otherwise every recorded publication lane is
/// resumed, a parked report yields its lane, and a free lane goes to a ready report before a
/// current answer. Only a new claim moves a report to the back of its priority group.
pub(in crate::workspace::landing) fn select(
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
                // A withdrawn report may still have an effect on GitHub. It costs its own lane.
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
