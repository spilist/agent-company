use super::state::{Selection, build};
use super::{Actor, App, Arc, IntoResponse, Json, Response, StatusCode, Value, json};
use axum::body::Bytes;
use std::{
    collections::HashMap,
    io::{BufWriter, Read},
    sync::Mutex,
    time::{Duration, Instant},
};

mod keep;
mod respond;
pub(super) use keep::{follow, keep_open};
pub(super) use respond::respond;

const MAX_STALE: Duration = Duration::from_secs(600);
const REBUILD_WAIT: Duration = Duration::from_millis(100);
const DRAWN_WAIT: Duration = Duration::from_secs(8);
const MAX_IDLE_ENTRIES: usize = 128;
const MAX_IDLE_BYTES: usize = 128 << 20;
const MAX_BODY_AGE: Duration = Duration::from_secs(60);
const MAX_FLIGHTS: usize = 4;
const UNFINISHED: Duration = Duration::from_secs(10);
const FOLLOWED: Duration = Duration::from_secs(15);

type Failure = (StatusCode, Value);

fn broken(error: impl std::fmt::Display) -> Failure {
    let body = json!({"error": error.to_string()});
    (StatusCode::INTERNAL_SERVER_ERROR, body)
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Wait {
    Held,
    Fresh,
}

#[derive(Debug)]
pub(super) struct Ready {
    pub tag: String,
    pub gzip: Bytes,
}

impl Ready {
    fn new(tag: String, value: &Value) -> crate::workspace::Result<Self> {
        let encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
        let mut encoder = BufWriter::new(encoder);
        serde_json::to_writer(&mut encoder, value)?;
        let gzip = encoder.into_inner().map_err(|e| e.into_error())?.finish()?;
        Ok(Self {
            tag,
            gzip: gzip.into(),
        })
    }

    fn raw(&self) -> std::io::Result<Vec<u8>> {
        let mut raw = Vec::with_capacity(self.gzip.len() * 4);
        flate2::read::GzDecoder::new(&self.gzip[..]).read_to_end(&mut raw)?;
        Ok(raw)
    }
}

type Build = dyn Fn(Option<&str>) -> Result<Option<Ready>, Failure> + Send + Sync;

struct Source {
    revision: Box<dyn Fn() -> Option<i64> + Send + Sync>,
    build: Box<Build>,
}

struct Held {
    began: Instant,
    at: Instant,
    made: Instant,
    changed: Instant,
    answer: Arc<Ready>,
    covers: u64,
}

struct Flight {
    covers: u64,
    began: Instant,
    revision: Option<i64>,
}

impl Flight {
    fn hung(&self, expiry: Duration) -> bool {
        self.began.elapsed() >= expiry / 20
    }
}

struct Slot {
    held: Option<Held>,
    flights: Vec<Flight>,
    requested: u64,
    finished: u64,
    failure: Option<(u64, Failure)>,
    waiters: usize,
    used: Instant,
    page: Option<(Instant, Arc<Source>)>,
    opened: Option<Instant>,
    done: tokio::sync::watch::Sender<u64>,
}

impl Slot {
    fn new() -> Self {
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

    fn outcome(&self, ticket: u64) -> Result<Arc<Ready>, Failure> {
        match (&self.held, &self.failure) {
            (Some(held), _) if held.covers >= ticket => Ok(held.answer.clone()),
            (_, Some((covers, failure))) if *covers >= ticket => Err(failure.clone()),
            _ => Err(broken("the view build ended without an answer")),
        }
    }

    fn usable(&self, floor: Option<Instant>, expiry: Duration) -> Option<&Arc<Ready>> {
        if self.flights.iter().any(|flight| flight.hung(expiry)) {
            return None;
        }
        self.held
            .as_ref()
            .filter(|held| self.failure.is_none() && Some(held.began) >= floor)
            .filter(|held| held.at.elapsed() < expiry)
            .map(|held| &held.answer)
    }

    fn idle(&self) -> bool {
        self.flights.is_empty() && self.requested == self.finished && self.waiters == 0
    }

    fn size(&self) -> usize {
        self.held.as_ref().map_or(0, |held| held.answer.gzip.len())
    }
}

struct Inner {
    slots: Mutex<HashMap<String, Slot>>,
    writes: Mutex<HashMap<String, Instant>>,
    wake: tokio::sync::Notify,
    wait: Duration,
    drawn: Duration,
    body_age: Duration,
    expiry: Duration,
    entries: usize,
    bytes: usize,
}

pub(super) struct Views(Arc<Inner>);

impl Default for Views {
    fn default() -> Self {
        let wait = std::env::var("AC_VIEW_WAIT_MS").ok();
        let wait = wait.and_then(|value| value.parse().ok());
        let wait = wait.map_or(REBUILD_WAIT, Duration::from_millis);
        Self::with_limits(wait, MAX_STALE, MAX_IDLE_ENTRIES, MAX_IDLE_BYTES)
    }
}

fn lock(inner: &Inner) -> std::sync::MutexGuard<'_, HashMap<String, Slot>> {
    inner.slots.lock().unwrap_or_else(|e| e.into_inner())
}

fn trim(inner: &Inner, slots: &mut HashMap<String, Slot>) {
    slots.retain(|_, slot| {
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

fn start(inner: &Arc<Inner>, key: &str, source: &Arc<Source>, slot: &mut Slot, covers: u64) {
    let began = Instant::now();
    slot.flights.push(Flight {
        covers,
        began,
        revision: (source.revision)(),
    });
    let (inner, key, source) = (inner.clone(), key.to_owned(), source.clone());
    tokio::task::spawn_blocking(move || run(&inner, &key, &source, covers, began));
}

fn run(inner: &Inner, key: &str, source: &Source, mut covers: u64, mut began: Instant) {
    loop {
        let known = lock(inner)
            .get(key)
            .and_then(|slot| slot.held.as_ref())
            .map(|held| (held.answer.clone(), held.made));
        let fresh = known
            .as_ref()
            .filter(|(_, made)| made.elapsed() < inner.body_age);
        let guarded = std::panic::AssertUnwindSafe(|| {
            (source.build)(fresh.map(|(held, _)| held.tag.as_str()))
        });
        let built = std::panic::catch_unwind(guarded)
            .unwrap_or_else(|_| Err(broken("the view build panicked")));
        let next = Instant::now();
        let revision = (source.revision)();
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
        if more {
            (covers, began) = (slot.requested, next);
            slot.flights.push(Flight {
                covers,
                began,
                revision,
            });
        }
        slot.done.send_modify(|count| *count += 1);
        if !more {
            trim(inner, &mut slots);
            return;
        }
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

struct Reader<'a> {
    actor: &'a str,
    known: Option<&'a str>,
    after: Option<&'a str>,
    patience: Wait,
}

impl Views {
    fn with_limits(wait: Duration, expiry: Duration, entries: usize, bytes: usize) -> Self {
        Self(Arc::new(Inner {
            slots: Mutex::default(),
            writes: Mutex::default(),
            wake: Default::default(),
            wait,
            drawn: wait.max(DRAWN_WAIT),
            body_age: MAX_BODY_AGE,
            expiry,
            entries,
            bytes,
        }))
    }

    fn follow(&self) {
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
                start(inner, key, &source, slot, ticket);
            }
        }
    }

    pub(super) fn wrote(&self, actor: &str) {
        let mut writes = self.0.writes.lock().unwrap_or_else(|e| e.into_inner());
        writes.retain(|_, at| at.elapsed() < 2 * self.0.expiry);
        writes.insert(actor.to_owned(), Instant::now());
    }

    pub(super) fn writing(&self, actor: &str) {
        self.wrote(actor);
        let mut writes = self.0.writes.lock().unwrap_or_else(|e| e.into_inner());
        writes.insert(actor.to_owned(), Instant::now() + UNFINISHED);
    }

    pub(super) fn announce(&self, actor: &str) {
        self.wrote(actor);
        self.0.wake.notify_one();
    }

    pub(super) fn opened(&self) {
        for (key, slot) in lock(&self.0).iter_mut() {
            if key.starts_with("board ") {
                slot.opened = Some(Instant::now());
            }
        }
    }

    async fn read(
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
        } = reader;
        let floor = {
            let writes = inner.writes.lock().unwrap_or_else(|e| e.into_inner());
            writes.get(actor).copied()
        };
        let seen = (source.revision)();
        let drawn = known.is_some() && patience == Wait::Held;
        let (ticket, floor, mut changed) = {
            let mut slots = lock(inner);
            let shown = after.and_then(|key| slots.get(key)?.held.as_ref());
            let shown = shown.map(|held| held.changed);
            let slot = slots.entry(key.to_owned()).or_insert_with(Slot::new);
            let floor = floor.max(slot.opened.max(shown).filter(|_| !drawn));
            let covering = slot.flights.iter().find(|flight| {
                patience == Wait::Held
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
                    start(inner, key, &source, slot, ticket);
                }
            }
            if drawn {
                slot.page = Some((Instant::now(), source.clone()));
            }
            slot.waiters += 1;
            (ticket, floor, slot.done.subscribe())
        };
        let _waiting = Waiting { inner, key };
        let deadline = Instant::now() + if drawn { inner.drawn } else { inner.wait };
        loop {
            let late = Instant::now() >= deadline;
            {
                let slots = lock(inner);
                if let Some(slot) = slots.get(key) {
                    if slot.finished >= ticket {
                        return slot.outcome(ticket).map(|answer| (answer, false));
                    }
                    if let Some(held) = slot.usable(floor, inner.expiry)
                        && patience == Wait::Held
                        && late
                    {
                        return Ok((held.clone(), true));
                    }
                }
            }
            let ended = if late {
                changed.changed().await
            } else {
                match tokio::time::timeout_at(deadline.into(), changed.changed()).await {
                    Ok(ended) => ended,
                    Err(_) => continue,
                }
            };
            ended.map_err(|_| broken("the view entry was dropped"))?;
        }
    }
}

pub(super) async fn read(
    app: &Arc<App>,
    actor: &Actor,
    kind: &'static str,
    known: Option<&str>,
    patience: Wait,
) -> Result<(Arc<Ready>, bool), Failure> {
    let revision = app.clone();
    let (builder, viewer) = (app.clone(), actor.clone());
    let source = Arc::new(Source {
        revision: Box::new(move || revision.revision()),
        build: Box::new(move |known| {
            build(&builder, &viewer, &Selection::default(), kind, known)
                .and_then(|(tag, view)| view.map(|view| Ready::new(tag, &view)).transpose())
                .map_err(|e| super::failure(e.as_ref()))
        }),
    });
    let first = format!("first {}", actor.0);
    let reader = Reader {
        actor: &actor.0,
        known,
        after: (kind == "board").then_some(&first),
        patience,
    };
    app.views
        .read(&format!("{kind} {}", actor.0), reader, source)
        .await
}

pub(super) fn refuse((status, body): Failure) -> (StatusCode, Json<Value>) {
    (status, Json(body))
}

#[cfg(test)]
#[path = "views_tests.rs"]
mod tests;
