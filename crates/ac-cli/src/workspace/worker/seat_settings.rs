//! Commander-only seat-loop switch and skip list in `workspace_settings`.
use super::Result;
use crate::workspace::types::{Command, Request};
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::Value;

/// The seat switch and the CLI skip list, stored in `workspace_settings` by
/// the commander-only `seat_loop` command. Nothing stored means off.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Settings {
    pub enabled: bool,
    pub skip: Vec<String>,
}

fn setting(db: &Connection, key: &str) -> Result<Option<i64>> {
    Ok(db
        .query_row(
            "SELECT value FROM workspace_settings WHERE key=?1",
            [key],
            |r| r.get(0),
        )
        .optional()?)
}

fn store(db: &Connection, key: &str, value: i64) -> Result<()> {
    db.execute(
        "INSERT INTO workspace_settings(key,value) VALUES(?1,?2) ON CONFLICT(key) DO UPDATE SET value=excluded.value",
        params![key, value],
    )?;
    Ok(())
}

/// `workspace_settings` stores integers, so the skip list is one key per CLI:
/// `seat_loop_skip_<cli>` is 1 exactly when the commander skips that CLI.
pub(crate) fn settings(db: &Connection) -> Result<Settings> {
    let enabled = setting(db, "seat_loop_enabled")?.unwrap_or(0) != 0;
    let mut skip: Vec<String> = skip_keys(db)?
        .into_iter()
        .filter(|(_, value)| *value != 0)
        .filter_map(|(key, _)| key.strip_prefix("seat_loop_skip_").map(str::to_owned))
        .collect();
    skip.sort();
    skip.dedup();
    Ok(Settings { enabled, skip })
}

/// Whether this machine's worker-agents file parses: rotation needs it, so
/// `init --check` asks here before the loop can start anything.
pub(crate) fn agents_readable() -> super::Result<()> {
    let path = super::seat::agents_path()?;
    let bytes = std::fs::read(&path)
        .map_err(|e| format!("Cannot read worker configuration {}: {e}", path.display()))?;
    serde_json::from_slice::<serde_json::Value>(&bytes)
        .map_err(|e| format!("Cannot read worker configuration {}: {e}", path.display()))?;
    Ok(())
}

/// `init --check` problems for turning the loop on: both keys and the
/// rotation file, named with the fix. The loop needs both keys because a
/// started worker whose resume key is absent would hold its slot forever.
pub(crate) fn init_problems() -> Vec<String> {
    let mut problems = Vec::new();
    for key in [
        "AC_SEAT_KEY",
        "AC_SEAT_TARGET",
        "AC_WORKER_RESUME_KEY",
        "AC_WORKER_RESUME_TARGET",
    ] {
        if std::env::var(key).is_err() {
            problems.push(format!(
                "MISSING {key} for the seat loop in the service environment. Fix: export {key} (seat and resume keys must name the current main) and restart the service."
            ));
        }
    }
    if let Err(error) = agents_readable() {
        problems.push(format!(
            "UNREADABLE worker-agents.json for rotation: {error}. Fix: write it with `ac workspace init` values, see Install.md."
        ));
    }
    problems
}

/// Whether a name is a worker adapter. The first group verifies its account
/// against the local login; the names below have no verifiable account
/// identity and are started by name.
pub(crate) fn known_cli(name: &str) -> bool {
    ac_agents::agent(name).is_some() || matches!(name, "muse" | "opencode")
}

/// Existing skip keys' suffixes: `seat_loop_skip_<cli>`.
fn skip_keys(db: &Connection) -> Result<Vec<(String, i64)>> {
    let mut stmt =
        db.prepare("SELECT key, value FROM workspace_settings WHERE key LIKE 'seat_loop_skip_%'")?;
    let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
    rows.collect::<rusqlite::Result<Vec<_>>>()
        .map_err(Into::into)
}

/// The commander-only `seat_loop` command. Enabled and the full skip list are
/// set together; the reason is required so the change stays attributable.
pub(crate) fn execute(db: &Connection, request: &Request) -> Result<Value> {
    let Command::SeatLoop {
        enabled,
        skip,
        reason,
    } = &request.command
    else {
        return Err("A seat_loop operation is required".into());
    };
    if reason.trim().is_empty() {
        return Err("Seat-loop reason cannot be empty".into());
    }
    for name in skip {
        if !known_cli(name) {
            return Err(format!("Unknown CLI {name} in seat-loop skip list").into());
        }
    }
    if skip.len() != skip.iter().collect::<std::collections::HashSet<_>>().len() {
        return Err("Seat-loop skip list must not repeat a CLI".into());
    }
    store(db, "seat_loop_enabled", i64::from(*enabled))?;
    // Clear the previous list first, then write the full new list.
    for (key, _) in skip_keys(db)? {
        store(db, &key, 0)?;
    }
    for name in skip {
        store(db, &format!("seat_loop_skip_{name}"), 1)?;
    }
    Ok(serde_json::json!({"enabled": enabled, "skip": skip, "reason": reason}))
}
