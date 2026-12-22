//! Whether a tick with a free slot can skip building the state: no task can be a seat candidate.
//!
//! The answer reads the tasks, conversation targets and holds that the state view is built
//! from, in one read transaction and with the same types. A task is checked with the
//! generated `seat_possible`. In Worker.lean, `favorable_facts_bound_every_candidate`
//! proves rejection holds for all predecessor, routing, incident and goal facts.
//! Anything unread or unparsable answers `None` and the tick reads the state as before.

use super::{Result, generated};
use crate::journal::{generated::Phase, types::Task};
use crate::workspace::types::Target;
use rusqlite::Connection;
use std::{collections::HashSet, fs, path::Path};

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Idle {
    /// No task is ready.
    NoReady,
    /// Ready tasks exist and none can start: how many are taken, held, or have no conversation.
    Held {
        taken: usize,
        held: usize,
        unrouted: usize,
    },
}

impl Idle {
    pub(super) fn reason(&self) -> String {
        match self {
            Self::NoReady => "no_work".to_owned(),
            Self::Held {
                taken,
                held,
                unrouted,
            } => format!(
                "ready_held: {} ready ({taken} taken, {held} held, {unrouted} without a conversation)",
                taken + held + unrouted
            ),
        }
    }
}

/// `Some` only when the journal proves that no task can be started at this snapshot.
pub(super) fn idle(db: &Connection) -> Option<Idle> {
    let tx = db.unchecked_transaction().ok()?;
    let version: u32 = tx
        .pragma_query_value(None, "user_version", |row| row.get(0))
        .ok()?;
    if version != crate::journal::store::SCHEMA_VERSION {
        return None;
    }
    // A task with one conversation free of a hold may be a candidate, whichever the view finds first.
    let mut open: HashSet<String> = HashSet::new();
    let mut targeted: HashSet<String> = HashSet::new();
    let mut statement = tx
        .prepare("SELECT w.target, h.seconds FROM workspace_threads w LEFT JOIN workspace_holds h ON h.thread = w.id")
        .ok()?;
    let rows = statement
        .query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, Option<i64>>(1)?))
        })
        .ok()?;
    for row in rows {
        let (target, seconds) = row.ok()?;
        let held = u64::try_from(seconds.unwrap_or(0)).ok()? > 0;
        if let Target::Task { id } = serde_json::from_str(&target).ok()? {
            if !held {
                open.insert(id.clone());
            }
            targeted.insert(id);
        }
    }
    let (mut taken, mut held, mut unrouted) = (0, 0, 0);
    // Parsed as `journal::store::query` parses them for the view, stopping at the first candidate.
    let mut statement = tx.prepare("SELECT document FROM tasks ORDER BY id").ok()?;
    let documents = statement
        .query_map([], |row| row.get::<_, String>(0))
        .ok()?;
    for document in documents {
        let task: Task = serde_json::from_str(&document.ok()?).ok()?;
        let ready = task.state.phase == Phase::Ready;
        let is_taken = task.current_sortie.is_some();
        let is_held = !open.contains(&task.id);
        if generated::seat_possible(ready, is_taken, is_held) {
            return None;
        }
        if ready {
            match (is_taken, targeted.contains(&task.id)) {
                (true, _) => taken += 1,
                (false, true) => held += 1,
                (false, false) => unrouted += 1,
            }
        }
    }
    Some(if taken + held + unrouted == 0 {
        Idle::NoReady
    } else {
        Idle::Held {
            taken,
            held,
            unrouted,
        }
    })
}

/// The seat key must still name main, as the state route would check it.
pub(super) fn authenticate_main(store: &Path, key: &Path, main: &str) -> Result<()> {
    let token =
        fs::read_to_string(key).map_err(|e| super::seat::fail(store, "authenticate main", e))?;
    let named = crate::workspace::credentials::authenticate(store, token.trim())
        .map_err(|e| super::seat::fail(store, "authenticate main", e))?;
    if named.as_deref() != Some(main) {
        return Err(super::seat::fail(
            store,
            "authenticate main",
            "invalid seat key",
        ));
    }
    Ok(())
}

pub(super) fn resume_preflight(store: &Path, main: &str) -> Option<String> {
    let Some(key) = std::env::var_os("AC_WORKER_RESUME_KEY").map(std::path::PathBuf::from) else {
        return Some("resume_missing: set AC_WORKER_RESUME_KEY to the current main key and restart the service".to_owned());
    };
    let target_missing = std::env::var("AC_WORKER_RESUME_TARGET").is_err()
        || std::env::var("AC_WORKER_RESUME_TARGET").is_ok_and(|v| v.is_empty());
    if target_missing {
        return Some("resume_target_missing: set AC_WORKER_RESUME_TARGET to a shell pane and restart the service".to_owned());
    }
    if super::seat::seat_credential(store, &key, main).is_none() {
        return Some(format!(
            "resume_key_mismatch: mint with ac workspace key STORE {main} and restart the service"
        ));
    }
    None
}

/// What a tick records when the fetched board selects nothing: landing, nothing ready, or ready
/// work that a question, route, goal or machine policy keeps from starting here.
pub(super) fn board_reason(view: &serde_json::Value, landing: bool) -> String {
    let ready = view["journal"]["tasks"].as_array().map_or(0, |tasks| {
        tasks
            .iter()
            .filter(|t| t["state"]["phase"] == "ready")
            .count()
    });
    match (landing, ready) {
        (true, _) => "landing".to_owned(),
        (false, 0) => "no_work".to_owned(),
        (false, n) => format!("ready_blocked: {n} ready, none startable here"),
    }
}

#[cfg(test)]
#[path = "seat_idle_tests.rs"]
mod tests;
