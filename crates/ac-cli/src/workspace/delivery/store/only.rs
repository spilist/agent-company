use super::{Refusal, generated};
use crate::workspace::{Result, board, delivery::types::Observation, lifecycle, types::Thread};
use rusqlite::Connection;
use std::collections::HashSet;

#[derive(Clone, Copy)]
pub struct Only<'a> {
    pub threads: &'a HashSet<String>,
    pub owners: &'a HashSet<String>,
    pub history: bool,
}

impl Only<'_> {
    pub(super) fn reached(
        self,
        db: &Connection,
        receivers: &[Observation],
        every: &[Thread],
    ) -> Result<Option<HashSet<String>>> {
        let main = lifecycle::main_session(db)?;
        let main_unreachable = receivers.iter().any(|seen| {
            Some(&seen.session) == main.as_ref()
                && (generated::receiver_blocked(seen.receiver, Refusal::Absent)
                    || !seen.refused.is_empty())
        });
        let stopped: HashSet<&str> = receivers
            .iter()
            .filter(|seen| self.owners.contains(seen.session.as_str()))
            .filter(|seen| board::told(seen).is_some())
            .map(|seen| seen.session.as_str())
            .collect();
        if main_unreachable || main.is_some_and(|main| stopped.contains(main.as_str())) {
            return Ok(None);
        }
        let waiting_for_stopped = every.iter().filter(|thread| {
            let session = thread.session.as_deref();
            session.is_some_and(|session| stopped.contains(session))
        });
        let mut threads = self.threads.clone();
        threads.extend(waiting_for_stopped.map(|thread| thread.id.clone()));
        Ok(Some(threads))
    }
}
