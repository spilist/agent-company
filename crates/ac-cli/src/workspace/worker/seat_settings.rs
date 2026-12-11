//! Commander-only seat-loop switch and skip list in `workspace_settings`.
use super::Result;
use crate::workspace::types::{Command, Request};
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::Value;

/// The seat switch and the CLI skip list, stored in `workspace_settings` by
/// the commander-only `seat_loop` command. Nothing stored means off.
/// `version` increments on every write, so a stale form is refused instead of
/// reverting a newer change.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Settings {
    pub enabled: bool,
    pub skip: Vec<String>,
    pub version: u64,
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
    let version = setting(db, "seat_loop_version")?.unwrap_or(0).max(0) as u64;
    let mut skip: Vec<String> = skip_keys(db)?
        .into_iter()
        .filter(|(_, value)| *value != 0)
        .filter_map(|(key, _)| key.strip_prefix("seat_loop_skip_").map(str::to_owned))
        .collect();
    skip.sort();
    skip.dedup();
    Ok(Settings {
        enabled,
        skip,
        version,
    })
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

/// The four machine values the seat loop needs, in the settings file. The
/// service loads that file as its environment (agent-company-workspace.service:
/// EnvironmentFile), so the file — not the caller's shell — is the source to
/// check.
const SEAT_KEYS: [&str; 4] = [
    "AC_SEAT_KEY",
    "AC_SEAT_TARGET",
    "AC_WORKER_RESUME_KEY",
    "AC_WORKER_RESUME_TARGET",
];

/// `init --check` problems for turning the loop on. A file with no seat value
/// means this machine does not want the loop and passes silently. A file with
/// any seat value expects all four, both credentials naming the current main,
/// and a readable rotation file. The keys themselves are paths from the file;
/// the store comes from the file too, so the journal can be opened for the main
/// check.
pub(crate) fn init_problems(file: &std::collections::BTreeMap<String, String>) -> Vec<String> {
    if !SEAT_KEYS.iter().any(|key| file.contains_key(*key)) {
        return Vec::new();
    }
    let mut problems = Vec::new();
    for key in SEAT_KEYS {
        if file.get(key).is_none_or(|value| value.is_empty()) {
            problems.push(format!(
                "MISSING {key} for the seat loop in the settings file. Fix: write {key} to the settings file (seat and resume keys must name the current main) and restart the service."
            ));
        }
    }
    let store_for_main = file
        .get("STORE")
        .filter(|store| !store.is_empty())
        .map(String::as_str);
    if store_for_main.is_none() {
        problems.push(
            "MISSING STORE for the seat loop in the settings file. Fix: run `ac workspace init` so STORE points at this machine's store, then restart the service.".to_owned(),
        );
    }
    if let (Some(key), Some(store)) = (file.get("AC_SEAT_KEY"), store_for_main) {
        let store = std::path::Path::new(store);
        let main: Option<String> = rusqlite::Connection::open_with_flags(
            store.join("journal.sqlite3"),
            rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
        )
        .ok()
        .and_then(|db| {
            db.query_row(
                "SELECT session FROM workspace_commissions WHERE role='main' AND revoked_at IS NULL",
                [],
                |row| row.get::<_, Option<String>>(0),
            )
            .optional()
            .ok()
            .flatten()
            .flatten()
        });
        match &main {
            None if !store.join("journal.sqlite3").exists() => {
                problems.push(format!(
                    "UNVERIFIED AC_SEAT_KEY against the current main in {}: the server has not started yet, so there is no bound main. Fix: start the server once, then run `ac workspace init --check` again.",
                    store.join("journal.sqlite3").display()
                ));
            }
            None => {
                problems.push(format!(
                    "UNVERIFIED AC_SEAT_KEY against the current main in {}: the store could not be read. Fix: make {} readable or start the server once, then run `ac workspace init --check` again.",
                    store.join("journal.sqlite3").display(),
                    store.join("journal.sqlite3").display()
                ));
            }
            Some(main) => {
                let credential = std::fs::read_to_string(key).unwrap_or_default();
                if credential.split_once(':').map(|(name, _)| name) != Some(main.as_str()) {
                    problems.push(format!(
                        "MISMATCH AC_SEAT_KEY in the settings file: it names {:?}, but the current main is {:?}. Fix: run `ac workspace key` for {main:?} and point the key at it, then restart the service.",
                        credential.split_once(':').map(|(name, _)| name).unwrap_or("unreadable"),
                        main
                    ));
                }
            }
        }
        if let (Some(main), Some(resume_key_path)) = (&main, file.get("AC_WORKER_RESUME_KEY")) {
            let resume = std::fs::read_to_string(resume_key_path).unwrap_or_default();
            if resume.split_once(':').map(|(name, _)| name) != Some(main.as_str()) {
                problems.push(format!(
                    "MISMATCH AC_WORKER_RESUME_KEY in the settings file: it names {:?}, but the current main is {:?}. Fix: run `ac workspace key` for {main:?} and point the key at it, then restart the service.",
                    resume.split_once(':').map(|(name, _)| name).unwrap_or("unreadable"),
                    main
                ));
            }
        }
        if let Some(main) = &main {
            let fallback = store.join("credentials").join(format!("{main}.key"));
            if !fallback.exists() {
                problems.push(format!(
                    "MISSING store credential for rotation in {}: it does not exist. Fix: run `ac workspace key` for {main:?} and restart the service.",
                    fallback.display()
                ));
            }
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
/// set together; the reason is required so the change stays attributable. The
/// caller must name the version it read: a missing or stale version is
/// refused, so an old tab cannot revert a newer change. This runs inside the
/// apply transaction, so the check and the writes commit together.
pub(crate) fn execute(db: &Connection, request: &Request) -> Result<Value> {
    let Command::SeatLoop {
        enabled,
        skip,
        reason,
        expected,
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
    let version = setting(db, "seat_loop_version")?.unwrap_or(0).max(0) as u64;
    if *expected != version {
        return Err(
            "Seat loop changed since this page loaded; read the current switch and save again"
                .into(),
        );
    }
    store(db, "seat_loop_enabled", i64::from(*enabled))?;
    // Clear the previous list first, then write the full new list.
    for (key, _) in skip_keys(db)? {
        store(db, &key, 0)?;
    }
    for name in skip {
        store(db, &format!("seat_loop_skip_{name}"), 1)?;
    }
    store(db, "seat_loop_version", (expected + 1) as i64)?;
    Ok(
        serde_json::json!({"enabled": enabled, "skip": skip, "reason": reason, "version": expected + 1}),
    )
}
