use super::{Failing, Result, generated, seat_settings};
use crate::slots;
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::Value;
use std::{
    fs,
    path::{Path, PathBuf},
    time::Duration,
};

pub(super) const STATE: &str = "state?seat=true";
pub(crate) const TRIGGER: &str = "seat";

pub(crate) fn agents_path() -> Result<PathBuf> {
    if let Some(path) = std::env::var_os("AC_WORKER_AGENTS").filter(|v| !v.is_empty()) {
        return Ok(path.into());
    }
    let home = std::env::var_os("HOME")
        .ok_or("Set HOME or AC_WORKER_AGENTS for this machine's worker configuration")?;
    Ok(Path::new(&home).join(".config/agent-company/worker-agents.json"))
}

pub(super) fn reserved_db(store: &Path) -> Result<Connection> {
    let db = Connection::open(store.join("worker-resume.sqlite"))?;
    db.busy_timeout(Duration::from_secs(5))?;
    db.execute_batch("CREATE TABLE IF NOT EXISTS seat_starts(name TEXT PRIMARY KEY, task TEXT NOT NULL, started_at INTEGER NOT NULL, state TEXT NOT NULL DEFAULT 'confirmed') STRICT; CREATE TABLE IF NOT EXISTS seat_state(key TEXT PRIMARY KEY, value TEXT NOT NULL) STRICT;")?;
    let _ = db.execute(
        "ALTER TABLE seat_starts ADD COLUMN state TEXT NOT NULL DEFAULT 'confirmed'",
        [],
    );
    Ok(db)
}

pub(crate) fn record_start(store: &Path, name: &str, task: &str) -> Result<()> {
    reserved_db(store)?.execute(
        "INSERT OR IGNORE INTO seat_starts(name,task,started_at,state) VALUES(?1,?2,unixepoch('now'),'requested')",
        params![name, task],
    )?;
    Ok(())
}

pub(crate) fn confirm_start(store: &Path, name: &str) -> Result<()> {
    let n = reserved_db(store)?.execute(
        "UPDATE seat_starts SET state='confirmed' WHERE name=?1",
        params![name],
    )?;
    if n == 0 {
        return Err(format!("The start ledger has no row for {name}").into());
    }
    Ok(())
}

pub(crate) fn forget_requested(store: &Path, name: &str) {
    let _ = reserved_db(store).map(|db| {
        let _ = db.execute(
            "DELETE FROM seat_starts WHERE name=?1 AND state='requested'",
            params![name],
        );
    });
}

/// Before requested starts were recorded, every row was a confirmed start.
pub(super) fn starts_query(db: &Connection) -> Result<Option<&'static str>> {
    let columns = db.query_row(
        "SELECT count(*), count(*) FILTER (WHERE name IN ('name','task','started_at')) FROM pragma_table_info('seat_starts')",
        [],
        |row| Ok((row.get::<_,i64>(0)?, row.get::<_,i64>(1)?)),
    )?;
    Ok(match columns {
        (0, _) => None,
        (3, 3) => Some("SELECT task,name,'confirmed' AS state FROM seat_starts"),
        _ => Some("SELECT task,name,state FROM seat_starts"),
    })
}

pub(super) fn read_db(store: &Path) -> Option<Connection> {
    let path = store.join("worker-resume.sqlite");
    if !path.exists() {
        return None;
    }
    Connection::open_with_flags(&path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).ok()
}

pub(super) fn read_state(store: &Path, key: &str) -> Option<String> {
    read_db(store)?
        .query_row("SELECT value FROM seat_state WHERE key=?1", [key], |r| {
            r.get(0)
        })
        .optional()
        .ok()
        .flatten()
}

pub(crate) struct Status {
    pub enabled: bool,
    pub seat: seat_settings::Settings,
    pub version: u64,
    pub reason: Option<String>,
    pub failing: Option<Failing>,
}

pub(crate) fn status(store: &Path, db: &Connection) -> Status {
    let seat = seat_settings::settings(db).unwrap_or_default();
    let missing = seat.enabled && std::env::var_os("AC_SEAT_KEY").is_none_or(|v| v.is_empty());
    let current = missing.then_some("needs AC_SEAT_KEY".to_owned());
    let stored = match (read_state(store, "reason"), read_state(store, "reason_at")) {
        (Some(reason), Some(at)) => Some(format!("{reason} (at {at} UTC)")),
        (Some(reason), None) => Some(reason),
        _ => None,
    };
    let recorded =
        || -> Option<Failing> { serde_json::from_str(&read_state(store, "failing")?).ok()? };
    let failing = if missing {
        Some(Failing::Act)
    } else {
        recorded().filter(|_| seat.enabled)
    };
    let list = slots::peek().unwrap_or_default();
    let failed = list["slots"].as_array().into_iter().flatten();
    let notes = failed.filter(|slot| slot["prepare_failed"] == true);
    let notes = notes.map(|slot| format!("Slot {} failed its last preparation", slot["slot"]));
    let reason = current.or(stored).into_iter().chain(notes);
    let reason = reason.reduce(|a, b| format!("{a}. {b}"));
    Status { enabled: seat.enabled, version: seat.version, seat, reason, failing }
}
pub(crate) fn candidates(view: &Value, main: &str) -> Vec<String> {
    let tasks = view["journal"]["tasks"].as_array();
    let threads = view["threads"].as_array();
    let questions = view["questions"].as_array();
    let goals = view["goals"].as_array();
    let sessions = view["sessions"].as_array();
    let (Some(tasks), Some(threads), Some(questions), Some(goals), Some(sessions)) =
        (tasks, threads, questions, goals, sessions)
    else {
        return Vec::new();
    };
    let registered: std::collections::HashSet<&str> = sessions
        .iter()
        .filter_map(|session| session["id"].as_str())
        .collect();
    let mut out: Vec<String> = Vec::new();
    for task in tasks {
        let id = task["id"].as_str().unwrap_or("");
        let ready = task["state"]["phase"] == "ready";
        let taken = !task["current_sortie"].is_null();
        if id.is_empty() || !generated::seat_possible(ready, taken, false) {
            continue;
        }
        let target = serde_json::json!({"kind":"task","id":id});
        let Some(thread) = threads.iter().find(|t| t["target"] == target) else {
            continue;
        };
        let held = thread["hold_seconds"].as_u64().unwrap_or(0) > 0;
        if !generated::seat_possible(ready, taken, held) {
            continue;
        }
        let predecessor = questions.iter().any(|q| {
            q["current"] == true
                && q["answer"].is_null()
                && (q["thread"]
                    .as_str()
                    .is_some_and(|th| th == thread["id"].as_str().unwrap_or(""))
                    || q["affects"].as_array().is_some_and(|a| a.contains(&target)))
        });
        let mission = task["mission"].as_str().unwrap_or("");
        let goal_ok = goals.iter().any(|g| {
            g["mission"] == mission
                && g["work"]
                    .as_array()
                    .is_some_and(|w| w.iter().any(|x| x["task"] == id && x["undecided"] == false))
        });
        let routed = match thread["session"].as_str() {
            None => true,
            Some(session) => session == main || !registered.contains(session),
        };
        if generated::seat_candidate(ready, taken, held, predecessor, routed, goal_ok) {
            out.push(id.to_owned());
        }
    }
    let order = view["order"].as_array().map_or(&[][..], Vec::as_slice);
    out.sort_by_key(|id| order.iter().position(|o| o == id).unwrap_or(usize::MAX));
    out
}
pub(super) fn landing_full(db: &Connection) -> Result<bool> {
    Ok(generated::landing_full(
        crate::workspace::landing::checks::load(db)?,
    ))
}

pub(super) fn available(view: &Value, main: &str, db: &Connection) -> Result<(Vec<String>, bool)> {
    let mut list = candidates(view, main);
    let before = list.len();
    if before > 0 && landing_full(db)? {
        list.retain(|id| {
            super::repository(view, &serde_json::json!(id)).is_ok_and(|slug| slug != "ac")
        });
    }
    let blocked = before > 0 && list.is_empty();
    Ok((list, blocked))
}

pub(super) fn seat_credential(store: &Path, key: &Path, main: &str) -> Option<PathBuf> {
    let names_main = |path: &Path| {
        fs::read_to_string(path)
            .ok()
            .and_then(|value| value.split_once(':').map(|(name, _)| name == main))
            .unwrap_or(false)
    };
    if names_main(key) {
        return Some(key.to_path_buf());
    }
    let fallback = store.join("credentials").join(format!("{main}.key"));
    names_main(&fallback).then_some(fallback)
}

pub(super) fn free_slots() -> Result<usize> {
    slots::availability().map(|(free, _)| free)
}

#[cfg(test)]
#[path = "seat_tests.rs"]
mod tests;
