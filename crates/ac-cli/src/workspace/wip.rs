use super::{
    Result,
    board::generated::wip_room,
    types::{Command, Request},
};
use crate::journal::types::{Mission, Task};
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::json;

/// The default open-goal WIP limit of a store that never stored one.
pub const DEFAULT_LIMIT: u64 = 5;
/// The smallest limit the commander may set.
pub const MIN_LIMIT: u64 = 1;
/// The largest limit the commander may set.
pub const MAX_LIMIT: u64 = 100;
const KEY: &str = "max_open_goals";

/// The stored open-goal WIP limit, or the default when no row is stored yet.
pub fn limit(db: &Connection) -> Result<u64> {
    let stored: Option<i64> = db
        .query_row(
            "SELECT value FROM workspace_settings WHERE key=?1",
            [KEY],
            |row| row.get(0),
        )
        .optional()?;
    Ok(stored.unwrap_or(DEFAULT_LIMIT as i64).try_into()?)
}

/// Open goals counted from the journal: a mission whose work is not closed is open.
pub fn open_count(db: &Connection) -> Result<u64> {
    Ok(open_goals(db)?.0)
}

fn open_goals(db: &Connection) -> Result<(u64, Vec<String>)> {
    let missions: Vec<Mission> =
        crate::journal::store::query(db, "SELECT document FROM missions ORDER BY id", [])?;
    let tasks: Vec<Task> =
        crate::journal::store::query(db, "SELECT document FROM tasks ORDER BY id", [])?;
    let outcomes = crate::journal::outcomes::query(db, None)?;
    let applied = crate::journal::outcomes::grouped(&outcomes, &tasks);
    let mut open = 0u64;
    let mut awaiting = Vec::new();
    for mission in &missions {
        let phases: Vec<_> = tasks
            .iter()
            .filter(|task| task.mission == mission.id)
            .map(|task| task.state.phase)
            .collect();
        let outcome = applied
            .get(mission.id.as_str())
            .copied()
            .flatten()
            .map(|row| row.outcome);
        if !super::board::generated::goal_closed(outcome, &phases) {
            open += 1;
            if !phases.is_empty() && super::board::generated::work_finished(&phases) {
                awaiting.push(mission.id.clone());
            }
        }
    }
    Ok((open, awaiting))
}

/// Refuse a new goal when the open count has reached the limit. The message names
/// both numbers and the two ways forward: close one goal first, or raise the limit.
pub fn require_room(db: &Connection) -> Result<()> {
    let limit = limit(db)?;
    let (open, awaiting) = open_goals(db)?;
    if !wip_room(open, limit) {
        let finished = if awaiting.is_empty() {
            String::new()
        } else {
            format!(
                " Work is finished on {}; close it with `conclude_goal`.",
                awaiting.join(", ")
            )
        };
        return Err(format!(
            "Open goals are at the WIP limit ({open} open, limit {limit}). No new goals are opened until one closes; add work under an existing goal with `work` or raise the limit with the `wip` operation.{finished}"
        )
        .into());
    }
    Ok(())
}

/// The snapshot view of the limit: how many goals are open, the limit, and whether
/// a new goal is now refused.
pub fn view(db: &Connection, goals: &[super::board::Goal]) -> Result<super::types::Wip> {
    let limit = limit(db)?;
    let open = goals.iter().filter(|goal| !goal.closed).count() as u64;
    Ok(super::types::Wip {
        max_open_goals: limit,
        open_goals: open,
        full: !wip_room(open, limit),
    })
}

/// Set the limit; the commander alone may call this, with a reason.
pub fn execute(db: &Connection, request: &Request, at: &str) -> Result<serde_json::Value> {
    let Command::Wip { limit, reason } = &request.command else {
        return Err("A WIP operation is required".into());
    };
    let _ = at;
    if !(MIN_LIMIT..=MAX_LIMIT).contains(limit) {
        return Err(format!("The WIP limit must be {MIN_LIMIT} to {MAX_LIMIT}").into());
    }
    super::operations::nonblank(reason, "WIP reason")?;
    db.execute(
        "INSERT INTO workspace_settings(key,value) VALUES(?1,?2) ON CONFLICT(key) DO UPDATE SET value=excluded.value",
        params![KEY, *limit as i64],
    )?;
    Ok(json!({"limit": limit, "open_goals": open_count(db)?, "reason": reason}))
}
