use super::{Failure, Ready, broken, change::Sent};
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

pub(super) const MAX_BODY_AGE: Duration = Duration::from_secs(60);
pub(super) const MAX_FLIGHTS: usize = 4;

type Build = dyn Fn(&Turn, Option<&str>) -> Result<Option<Ready>, Failure> + Send + Sync;

pub(in crate::workspace::server) struct Source {
    pub(in crate::workspace::server) revision: Box<dyn Fn() -> Option<i64> + Send + Sync>,
    pub(in crate::workspace::server) build: Box<Build>,
}

pub(super) struct Held {
    pub(super) began: Instant,
    pub(super) at: Instant,
    pub(super) made: Instant,
    pub(super) changed: Instant,
    pub(super) answer: Arc<Ready>,
    pub(super) covers: u64,
}

pub(super) struct Flight {
    pub(super) queued: Option<tokio::task::AbortHandle>,
    pub(super) covers: u64,
    pub(super) began: Instant,
    pub(super) revision: Option<i64>,
}

impl Flight {
    pub(super) fn hung(&self, expiry: Duration) -> bool {
        self.queued.is_none() && self.began.elapsed() >= expiry / 20
    }
}

pub(super) struct Slot {
    pub(super) held: Option<Held>,
    pub(super) flights: Vec<Flight>,
    pub(super) requested: u64,
    pub(super) finished: u64,
    pub(super) failure: Option<(u64, Failure)>,
    pub(super) waiters: usize,
    pub(super) used: Instant,
    pub(super) page: Option<(Instant, Arc<Source>)>,
    pub(super) opened: Option<Instant>,
    pub(super) done: tokio::sync::watch::Sender<u64>,
}

impl Slot {
    pub(super) fn new() -> Self {
        Self {
            held: None,
            flights: Vec::new(),
            requested: 0,
            finished: 0,
            failure: None,
            waiters: 0,
            used: Instant::now(),
            page: None,
            opened: None,
            done: tokio::sync::watch::channel(0).0,
        }
    }

    pub(super) fn outcome(&self, ticket: u64) -> Result<Arc<Ready>, Failure> {
        match (&self.held, &self.failure) {
            (Some(held), _) if held.covers >= ticket => Ok(held.answer.clone()),
            (_, Some((covers, failure))) if *covers >= ticket => Err(failure.clone()),
            _ => Err(broken("the view build ended without an answer")),
        }
    }

    pub(super) fn usable(&self, floor: Option<Instant>, expiry: Duration) -> Option<&Arc<Ready>> {
        if self.flights.iter().any(|flight| flight.hung(expiry)) {
            return None;
        }
        self.held
            .as_ref()
            .filter(|held| self.failure.is_none() && Some(held.began) >= floor)
            .filter(|held| held.at.elapsed() < expiry)
            .map(|held| &held.answer)
    }

    pub(super) fn idle(&self) -> bool {
        self.flights.is_empty() && self.requested == self.finished && self.waiters == 0
    }

    pub(super) fn size(&self) -> usize {
        self.held.as_ref().map_or(0, |held| held.answer.gzip.len())
    }
}

pub(super) struct Inner {
    pub(super) sent: Sent,
    pub(super) builds: Arc<tokio::sync::Semaphore>,
    pub(super) late: Arc<tokio::sync::Semaphore>,
    pub(super) first: Arc<tokio::sync::Semaphore>,
    pub(super) grace: Duration,
    pub(super) slots: Mutex<HashMap<String, Slot>>,
    pub(super) writes: Mutex<HashMap<String, Instant>>,
    pub(super) written: Mutex<HashMap<String, u64>>,
    pub(super) wake: tokio::sync::Notify,
    pub(super) wait: Duration,
    pub(super) drawn: Duration,
    pub(super) cold: Duration,
    pub(super) expiry: Duration,
    pub(super) entries: usize,
    pub(super) bytes: usize,
}

pub(super) fn lock(inner: &Inner) -> std::sync::MutexGuard<'_, HashMap<String, Slot>> {
    inner.slots.lock().unwrap_or_else(|e| e.into_inner())
}

pub(super) fn trim(inner: &Inner, slots: &mut HashMap<String, Slot>) {
    slots.retain(|_, slot| {
        slot.give_back(inner.grace);
        let kept = slot.held.as_ref();
        !slot.idle() || kept.is_some_and(|held| held.at.elapsed() < inner.expiry)
    });
    let mut idle: Vec<(Instant, String, usize)> = slots
        .iter()
        .filter(|(_, slot)| slot.idle())
        .map(|(key, slot)| (slot.used, key.clone(), slot.size()))
        .collect();
    let (mut count, mut bytes) = (idle.len(), idle.iter().map(|row| row.2).sum::<usize>());
    idle.sort();
    for (_, key, size) in idle {
        if count <= inner.entries && bytes <= inner.bytes {
            break;
        }
        slots.remove(&key);
        count -= 1;
        bytes -= size;
    }
}

fn run(
    inner: &Arc<Inner>,
    key: &str,
    source: &Arc<Source>,
    turn: &Turn,
    covers: u64,
    began: Instant,
) {
    let known = lock(inner)
        .get(key)
        .and_then(|slot| slot.held.as_ref())
        .map(|held| (held.answer.clone(), held.made));
    let fresh = known
        .as_ref()
        .filter(|(_, made)| made.elapsed() < MAX_BODY_AGE);
    let guarded = std::panic::AssertUnwindSafe(|| {
        (source.build)(turn, fresh.map(|(held, _)| held.stamp.as_str()))
    });
    let built = std::panic::catch_unwind(guarded)
        .unwrap_or_else(|_| Err(broken("the view build panicked")));
    let mut slots = lock(inner);
    let Some(slot) = slots.get_mut(key) else {
        return;
    };
    let answer = match built {
        Ok(Some(ready)) => Ok((Arc::new(ready), Instant::now())),
        Ok(None) => known.ok_or_else(|| broken("the view build ended without an answer")),
        Err(failure) => Err(failure),
    };
    slot.flights.retain(|flight| flight.covers != covers);
    if covers > slot.finished {
        slot.finished = covers;
        match answer {
            Ok((answer, made)) => {
                let at = Instant::now();
                let same = slot
                    .held
                    .as_ref()
                    .filter(|held| held.answer.tag == answer.tag);
                slot.held = Some(Held {
                    began,
                    at,
                    made,
                    changed: same.map_or(at, |held| held.changed),
                    answer,
                    covers,
                });
                slot.failure = None;
            }
            Err(failure) => slot.failure = Some((covers, failure)),
        }
    }
    let coming = slot.flights.iter().map(|flight| flight.covers).max();
    let more = slot.requested > slot.finished.max(coming.unwrap_or(0));
    slot.done.send_modify(|count| *count += 1);
    if !more {
        trim(inner, &mut slots);
        return;
    }
    drop(slots);
    let revision = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| (source.revision)()))
        .ok()
        .flatten();
    let mut slots = lock(inner);
    if let Some(slot) = slots.get_mut(key) {
        let coming = slot.flights.iter().map(|flight| flight.covers).max();
        if slot.requested > slot.finished.max(coming.unwrap_or(0))
            && slot.flights.len() < MAX_FLIGHTS
        {
            let next = slot.requested;
            start(inner, key, source, slot, next, revision);
        }
    }
    trim(inner, &mut slots);
}

pub(in crate::workspace::server) struct Turn(#[allow(dead_code)] tokio::sync::OwnedSemaphorePermit);

type Next = std::pin::Pin<Box<dyn Future<Output = Turn> + Send>>;

pub(super) fn next_turn(inner: &Arc<Inner>, first: bool) -> Result<Turn, Next> {
    if first && let Ok(turn) = inner.first.clone().try_acquire_owned() {
        return Ok(Turn(turn));
    }
    let take = async |turns: &Arc<tokio::sync::Semaphore>| {
        let turn = turns.clone().acquire_owned().await;
        Turn(turn.expect("the turns are never closed"))
    };
    let inner = inner.clone();
    let mut next: Next = Box::pin(async move {
        let late = async {
            tokio::time::sleep(inner.expiry / 20).await;
            take(&inner.late).await
        };
        let own = async {
            match first {
                true => take(&inner.first).await,
                false => std::future::pending().await,
            }
        };
        tokio::select! {
            biased;
            turn = take(&inner.builds) => turn,
            turn = own => turn,
            turn = late => turn,
        }
    });
    let mut idle = std::task::Context::from_waker(std::task::Waker::noop());
    match next.as_mut().poll(&mut idle) {
        std::task::Poll::Ready(turn) => Ok(turn),
        std::task::Poll::Pending => Err(next),
    }
}

impl Slot {
    fn give_back(&mut self, grace: Duration) {
        if self.waiters > 0 || self.used.elapsed() < grace {
            return;
        }
        let before = self.flights.len();
        self.flights.retain(|flight| {
            let queued = flight.queued.as_ref();
            queued.inspect(|task| task.abort()).is_none()
        });
        if self.flights.len() < before {
            let coming = self.flights.iter().map(|flight| flight.covers).max();
            self.requested = self.finished.max(coming.unwrap_or(0));
        }
    }
}

pub(super) fn start(
    inner: &Arc<Inner>,
    key: &str,
    source: &Arc<Source>,
    slot: &mut Slot,
    covers: u64,
    revision: Option<i64>,
) {
    let began = Instant::now();
    let taken = next_turn(inner, key.starts_with("first"));
    let (views, key, source) = (inner.clone(), key.to_owned(), source.clone());
    let queued = match taken {
        Ok(turn) => {
            tokio::task::spawn_blocking(move || run(&views, &key, &source, &turn, covers, began));
            None
        }
        Err(next) => {
            let task = tokio::spawn(async move {
                let turn = next.await;
                tokio::task::spawn_blocking(move || {
                    if let Some(began) = leave_queue(&views, &key, &source, covers) {
                        run(&views, &key, &source, &turn, covers, began);
                    }
                });
            });
            Some(task.abort_handle())
        }
    };
    slot.flights.push(Flight {
        queued,
        covers,
        began,
        revision,
    });
}

pub(super) fn leave_queue(
    inner: &Inner,
    key: &str,
    source: &Source,
    covers: u64,
) -> Option<Instant> {
    let (revision, began) = ((source.revision)(), Instant::now());
    let mut slots = lock(inner);
    trim(inner, &mut slots);
    let mut flights = slots.get_mut(key)?.flights.iter_mut();
    let flight = flights.find(|flight| flight.covers == covers && flight.queued.is_some())?;
    (flight.queued, flight.began, flight.revision) = (None, began, revision);
    Some(began)
}
