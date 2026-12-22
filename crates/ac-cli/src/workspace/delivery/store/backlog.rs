//! The unread selection both delivery patrols read, taken again only after something it reads moved.
//!
//! Selecting asks the delivery rules about every unacknowledged message ever written, while most
//! commits are a controller's own bookkeeping. `STAMP` is the cheap question asked first. It only
//! schedules: `claim` selects again inside its own write transaction before anything is sent, so a
//! change the stamp cannot see delays a message until `FULL_CHECK` and never sends a wrong one.
use super::{Delivery, Result, WATCHED, hook};
use crate::journal;
use rusqlite::{Connection, OptionalExtension};
use std::{
    collections::BTreeMap,
    path::Path,
    sync::Mutex,
    time::{Duration, Instant},
};

/// The selection is taken again this often whatever the stamp says.
pub(in crate::workspace) const FULL_CHECK: Duration = Duration::from_secs(60);

/// Every workspace command but `observe` leaves a request. The rest names the rows a controller
/// writes without one: its notices, sends taken and withdrawn, occurrences the clock settles, issue
/// watches, finished schedule runs, adopted publications and the conversations it opens. A withdrawn
/// send frees its rowid for the next one, so the last send is known by its random identity.
const STAMP: &str = "SELECT json_array(
    (SELECT sequence FROM workspace_requests WHERE json_extract(request,'$.command.operation') IS NOT 'observe'
        ORDER BY sequence DESC LIMIT 1),
    (SELECT MAX(sequence) FROM journal),
    (SELECT MAX(sequence) FROM workspace_comments),
    (SELECT MAX(sequence) FROM workspace_amendments),
    (SELECT json_array(COUNT(*),COUNT(seen_at)) FROM workspace_deliveries),
    (SELECT id FROM workspace_deliveries ORDER BY rowid DESC LIMIT 1),
    (SELECT json_array(COUNT(*),MAX(id),COUNT(ended_at),MAX(ended_at)) FROM workspace_occurrences),
    (SELECT json_array(COUNT(*),COUNT(stopped_at)) FROM workspace_issue_watches),
    (SELECT json_array(COUNT(finished_at),MAX(finished_at)) FROM workspace_schedule_runs),
    (SELECT json_array(COUNT(*),COUNT(resolved_at)) FROM workspace_publications),
    (SELECT MAX(rowid) FROM workspace_threads))";
/// Only a store with a landing queue has these.
const LANDING: [(&str, &str); 2] = [
    (
        "landing_progress",
        "SELECT json_group_array(json_array(task,report,status)) FROM landing_progress",
    ),
    (
        "landing_checks",
        "SELECT json_group_array(json_array(report,snapshot)) FROM landing_checks",
    ),
];

fn stamp(db: &Connection) -> Result<Vec<String>> {
    let mut seen = vec![db.query_row(STAMP, [], |r| r.get(0))?];
    for (table, rows) in LANDING {
        if db.table_exists(None, table)? {
            seen.extend(db.query_row(rows, [], |r| r.get(0)).optional()?);
        }
    }
    Ok(seen)
}

#[derive(Clone)]
pub(super) struct Selected {
    pub(super) main: Option<String>,
    /// Receivers with unread input, and whether each needs the hook channel.
    pub(super) waiting: BTreeMap<String, bool>,
    pub(super) marked: bool,
    /// Sends no pane has shown yet.
    pub(super) open: Vec<Delivery>,
    /// Main owes a reply.
    pub(super) nudging: bool,
}

#[derive(Default)]
pub(in crate::workspace) struct Backlog(Mutex<Option<(Vec<String>, Instant, Selected)>>);

impl Backlog {
    /// The patrol that arrives second waits for the first one's selection instead of repeating it.
    pub(super) fn read(&self, db: &Connection, root: &Path, endpoint: &str) -> Result<Selected> {
        let mut last = self
            .0
            .lock()
            .map_err(|_| "Delivery selection lock failed")?;
        // Sampled before every read below: a commit in between is selected once more next time.
        let now = stamp(db)?;
        if let Some((seen, at, selected)) = &*last
            && *seen == now
            && at.elapsed() < FULL_CHECK
        {
            return Ok(selected.clone());
        }
        let main = crate::workspace::lifecycle::main_session(db)?;
        let nudging = main.is_some()
            && crate::workspace::owed::all(db)?
                .iter()
                .any(|owed| Some(&owed.session) == main.as_ref());
        let (waiting, marked) = hook::mark(db, root, endpoint, super::super::Mark::Dispatch)?;
        // A hook marker that could not be written is tried again on the next pass.
        let unwritten = !marked && waiting.values().any(|needs_hook| *needs_hook);
        let selected = Selected {
            main,
            waiting,
            marked,
            open: journal::store::query(db, &format!("SELECT document {WATCHED}"), [])?,
            nudging,
        };
        *last = (!unwritten).then(|| (now, Instant::now(), selected.clone()));
        Ok(selected)
    }
}

#[cfg(test)]
#[path = "backlog_tests.rs"]
mod tests;
