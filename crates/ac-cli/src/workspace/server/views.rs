use super::{Arc, Failure, IntoResponse, Json, Response, StatusCode, Value, broken, json};
use axum::body::Bytes;
use std::{
    sync::Mutex,
    time::{Duration, Instant},
};

mod change;
mod content;
mod pack;
mod respond;
mod slots;
pub(super) use content::Ready;
use respond::still_building;
pub(super) use respond::{VARY, building, holds, respond, unchanged};
use slots::{Inner, MAX_FLIGHTS, Slot, lock, next_turn, start, trim};
pub(super) use slots::{Source, Turn};

const MAX_STALE: Duration = Duration::from_secs(600);
const REBUILD_WAIT: Duration = Duration::from_millis(100);
const DRAWN_WAIT: Duration = Duration::from_secs(8);
const COLD_WAIT: Duration = Duration::from_secs(3);
const MAX_IDLE_ENTRIES: usize = 128;
const MAX_IDLE_BYTES: usize = 128 << 20;
pub(super) const MAX_BUILDS: usize = 4;
const MAX_LATE: usize = 3;
const FOLLOWED: Duration = Duration::from_secs(15);
const UNFINISHED: Duration = Duration::from_secs(10);

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Wait {
    Held,
    Bounded,
    Fresh,
}

#[derive(Clone)]
pub(super) struct Views(Arc<Inner>);

impl Default for Views {
    fn default() -> Self {
        let wait = std::env::var("AC_VIEW_WAIT_MS").ok();
        let wait = wait.and_then(|value| value.parse().ok());
        let wait = wait.map_or(REBUILD_WAIT, Duration::from_millis);
        Self::with_limits(wait, MAX_STALE, MAX_IDLE_ENTRIES, MAX_IDLE_BYTES)
    }
}

struct Waiting<'a> {
    inner: &'a Inner,
    key: &'a str,
}

impl Drop for Waiting<'_> {
    fn drop(&mut self) {
        let mut slots = lock(self.inner);
        if let Some(slot) = slots.get_mut(self.key) {
            slot.waiters -= 1;
            slot.used = Instant::now();
        }
        trim(self.inner, &mut slots);
    }
}

pub(super) struct Reader<'a> {
    pub(super) actor: &'a str,
    pub(super) known: Option<&'a str>,
    pub(super) after: Option<&'a str>,
    pub(super) patience: Wait,
    pub(super) ahead: bool,
}

impl Views {
    fn with_limits(wait: Duration, expiry: Duration, entries: usize, bytes: usize) -> Self {
        Self(Arc::new(Inner {
            sent: Default::default(),
            builds: Arc::new(tokio::sync::Semaphore::new(MAX_BUILDS)),
            late: Arc::new(tokio::sync::Semaphore::new(MAX_LATE)),
            first: Arc::new(tokio::sync::Semaphore::new(1)),
            grace: FOLLOWED,
            slots: Mutex::default(),
            writes: Mutex::default(),
            written: Mutex::default(),
            wake: Default::default(),
            wait,
            drawn: wait.max(DRAWN_WAIT),
            cold: COLD_WAIT,
            expiry,
            entries,
            bytes,
        }))
    }

    fn floor(&self, actor: &str, at: Instant) {
        let mut writes = self.0.writes.lock().unwrap_or_else(|e| e.into_inner());
        writes.retain(|_, at| at.elapsed() < 2 * self.0.expiry);
        writes.insert(actor.to_owned(), at);
    }

    fn count(&self, actor: &str) {
        let mut written = self.0.written.lock().unwrap_or_else(|e| e.into_inner());
        *written.entry(actor.to_owned()).or_default() += 1;
    }

    pub(super) fn written(&self, actor: &str) -> u64 {
        let written = self.0.written.lock().unwrap_or_else(|e| e.into_inner());
        written.get(actor).copied().unwrap_or_default()
    }

    pub(super) fn wrote(&self, actor: &str) {
        self.count(actor);
        self.floor(actor, Instant::now());
    }

    pub(super) fn writing(&self, actor: &str) {
        self.count(actor);
        self.floor(actor, Instant::now() + UNFINISHED);
    }

    pub(super) fn announce(&self, actor: &str) {
        self.floor(actor, Instant::now());
        self.0.wake.notify_one();
    }

    pub(super) async fn woken(&self) {
        self.0.wake.notified().await;
    }

    pub(super) fn sent(&self) -> &change::Sent {
        &self.0.sent
    }

    pub(super) fn follow(&self, revision: Option<i64>) {
        let inner = &self.0;
        for (key, slot) in lock(inner).iter_mut() {
            let Some((_, source)) = slot
                .page
                .as_ref()
                .filter(|(read, _)| read.elapsed() < FOLLOWED)
            else {
                continue;
            };
            let source = source.clone();
            if slot.flights.is_empty() {
                slot.requested += 1;
                let ticket = slot.requested;
                start(inner, key, &source, slot, ticket, revision);
            }
        }
    }

    pub(super) fn opened(&self) {
        for (key, slot) in lock(&self.0).iter_mut() {
            if key.starts_with("board ") {
                slot.opened = Some(Instant::now());
            }
        }
    }

    pub(super) async fn turn(&self, kind: &str) -> Turn {
        match next_turn(&self.0, kind == "first") {
            Ok(turn) => turn,
            Err(next) => next.await,
        }
    }

    pub(super) async fn read(
        &self,
        key: &str,
        reader: Reader<'_>,
        source: Arc<Source>,
    ) -> Result<(Arc<Ready>, bool), Failure> {
        let inner = &self.0;
        let Reader {
            actor,
            known,
            after,
            patience,
            ahead,
        } = reader;
        let floor = {
            let writes = inner.writes.lock().unwrap_or_else(|e| e.into_inner());
            writes.get(actor).copied()
        };
        let revision = source.clone();
        let seen = tokio::task::spawn_blocking(move || (revision.revision)())
            .await
            .map_err(broken)?;
        let drawn = known.is_some() && patience != Wait::Fresh;
        let (ticket, floor, mut changed) = {
            let mut slots = lock(inner);
            let shown = after.and_then(|key| slots.get(key)?.held.as_ref());
            let shown = shown.map(|held| held.changed);
            let slot = slots.entry(key.to_owned()).or_insert_with(Slot::new);
            let floor = floor.max(slot.opened.max(shown).filter(|_| !drawn));
            let covering = slot.flights.iter().find(|flight| {
                flight.queued.is_some()
                    || patience != Wait::Fresh
                        && seen.is_some()
                        && flight.revision >= seen
                        && Some(flight.began) >= floor
                        && !flight.hung(inner.expiry)
            });
            let ticket = covering.map_or(slot.requested + 1, |flight| flight.covers);
            if covering.is_none() {
                slot.requested = ticket;
                let mut live = slot
                    .flights
                    .iter()
                    .filter(|flight| !flight.hung(inner.expiry));
                let behind = match (live.next(), live.next()) {
                    (None, _) => true,
                    (Some(flight), None) => drawn || Some(flight.began) < floor,
                    _ => false,
                };
                if behind && slot.flights.len() < MAX_FLIGHTS {
                    start(inner, key, &source, slot, ticket, seen);
                }
            }
            if ahead && drawn {
                slot.page = Some((Instant::now(), source.clone()));
            }
            slot.waiters += 1;
            (ticket, floor, slot.done.subscribe())
        };
        let _waiting = Waiting { inner, key };
        let asked = Instant::now();
        let deadline = asked + if drawn { inner.drawn } else { inner.wait };
        let cold = (patience == Wait::Bounded).then(|| deadline.max(asked + inner.cold));
        loop {
            let late = Instant::now() >= deadline;
            {
                let slots = lock(inner);
                if let Some(slot) = slots.get(key) {
                    if slot.finished >= ticket {
                        return slot.outcome(ticket).map(|answer| (answer, false));
                    }
                    if let Some(held) = slot.usable(floor, inner.expiry)
                        && patience != Wait::Fresh
                        && late
                    {
                        return Ok((held.clone(), true));
                    }
                }
            }
            let ended = match (late, cold) {
                (true, Some(cold)) if Instant::now() >= cold => return Err(still_building()),
                (true, None) => changed.changed().await,
                (_, cold) => {
                    let until = cold.filter(|_| late).unwrap_or(deadline);
                    match tokio::time::timeout_at(until.into(), changed.changed()).await {
                        Ok(ended) => ended,
                        Err(_) => continue,
                    }
                }
            };
            ended.map_err(|_| broken("the view entry was dropped"))?;
        }
    }
}

#[cfg(test)]
#[path = "views_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "views_bounded_tests.rs"]
mod bounded_tests;
