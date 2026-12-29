use super::{Checks, Delivery, Message, Notices, Result};
use crate::{
    delivery::{
        marker::{self, Mark},
        types::Targets,
    },
    journal,
};
use rusqlite::Connection;
use std::{
    collections::BTreeMap,
    path::Path,
    sync::Mutex,
    time::{Duration, Instant},
};
pub(super) const WATCHED: &str = "FROM workspace_deliveries d WHERE seen_at IS NULL AND json_extract(document,'$.hook') IS NULL AND rowid=(SELECT MAX(rowid) FROM workspace_deliveries WHERE session=d.session)";
const STAMP: &str = "SELECT json_array(
    (SELECT sequence FROM workspace_requests WHERE json_extract(request,'$.command.operation') IS NOT 'observe'
        ORDER BY sequence DESC LIMIT 1),
    (SELECT MAX(sequence) FROM journal),
    (SELECT MAX(sequence) FROM workspace_comments),
    (SELECT MAX(sequence) FROM workspace_amendments),
    (SELECT json_array(COUNT(*),COUNT(seen_at)) FROM workspace_deliveries),
    (SELECT id FROM workspace_deliveries ORDER BY rowid DESC LIMIT 1),
    (SELECT json_array(COUNT(*),MAX(id),COUNT(ended_at),MAX(ended_at)) FROM workspace_occurrences),
    (SELECT json_array(COUNT(*),COUNT(resolved_at)) FROM workspace_publications),
    (SELECT json_array(COUNT(*),MAX(json_extract(document,'$.observed_at'))) FROM workspace_receivers WHERE json_array_length(json_extract(document,'$.missed'))>0),
    (SELECT MAX(rowid) FROM workspace_threads))";

fn stamp(db: &Connection, notices: &Notices) -> Result<Vec<String>> {
    let mut seen = (notices.sources)(db)?;
    seen.push(db.query_row(STAMP, [], |r| r.get(0))?);
    Ok(seen)
}

#[derive(Clone)]
pub(super) struct Selected {
    pub(super) main: Option<String>,
    pub(super) waiting: BTreeMap<String, bool>,
    pub(super) marked: bool,
    pub(super) open: Vec<Delivery>,
    pub(super) nudging: bool,
    pub(super) recheck: Duration,
    pub(super) targets: Targets,
}

const AFTER_SCAN_CACHE: Duration = Duration::from_secs(1);

struct Absence {
    finished: Instant,
    messages: Vec<Message>,
    roster: Vec<(String, String)>,
}

pub struct Backlog {
    pub(super) checks: Checks,
    full_check: Duration,
    last: Mutex<Option<(Vec<String>, Instant, Selected)>>,
    provisional: Mutex<BTreeMap<String, Absence>>,
}

impl Backlog {
    pub fn new(checks: Checks, full_check: Duration) -> Self {
        Self {
            checks,
            full_check,
            last: Mutex::default(),
            provisional: Mutex::default(),
        }
    }

    pub(super) fn forget_outside(
        &self,
        belongs: impl Fn(&str) -> bool,
        waiting: &BTreeMap<String, bool>,
    ) -> Result<()> {
        self.provisional
            .lock()
            .map_err(|_| "Delivery absence lock failed")?
            .retain(|id, _| !belongs(id) || waiting.contains_key(id));
        Ok(())
    }

    pub(super) fn confirm_absent(
        &self,
        session: &str,
        (started, finished): (Instant, Instant),
        roster: &[(String, String)],
        missed: Option<&[Message]>,
    ) -> Result<bool> {
        let mut held = self
            .provisional
            .lock()
            .map_err(|_| "Delivery absence lock failed")?;
        let Some(current) = missed.filter(|m| !m.is_empty()) else {
            held.remove(session);
            return Ok(false);
        };
        if let Some(saved) = held.get(session)
            && saved.messages == current
            && saved.roster == roster
        {
            if started.saturating_duration_since(saved.finished) >= AFTER_SCAN_CACHE {
                held.remove(session);
                return Ok(true);
            }
            return Ok(false);
        }
        held.insert(
            session.to_owned(),
            Absence {
                finished,
                messages: current.to_vec(),
                roster: roster.to_vec(),
            },
        );
        Ok(false)
    }

    pub(super) fn read(&self, db: &Connection, root: &Path, endpoint: &str) -> Result<Selected> {
        let mut last = self
            .last
            .lock()
            .map_err(|_| "Delivery selection lock failed")?;
        let now = stamp(db, &self.checks.notices)?;
        if let Some((seen, at, selected)) = &*last
            && *seen == now
            && at.elapsed() < self.full_check
        {
            let recheck = self.full_check.saturating_sub(at.elapsed());
            return Ok(Selected {
                recheck,
                ..selected.clone()
            });
        }
        let main = crate::threads::lifecycle::main_session(db)?;
        let nudging = main.is_some()
            && crate::threads::owed::all(db)?
                .iter()
                .any(|owed| Some(&owed.session) == main.as_ref());
        let (waiting, marked, targets) =
            marker::mark(db, root, endpoint, Mark::Dispatch, &self.checks.notices)?;
        let unwritten = !marked && waiting.values().any(|needs_hook| *needs_hook);
        let selected = Selected {
            main,
            waiting,
            marked,
            open: journal::store::query(db, &format!("SELECT document {WATCHED}"), [])?,
            nudging,
            recheck: self.full_check,
            targets,
        };
        *last = (!unwritten).then(|| (now, Instant::now(), selected.clone()));
        Ok(selected)
    }
}

#[cfg(test)]
#[path = "backlog_tests.rs"]
mod tests;
