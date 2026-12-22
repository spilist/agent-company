use super::state::{Prepared, ScreenHeaders, Selection, Source as From, build};
use super::{Actor, App, Arc, Json, StatusCode, Value, json};
use axum::body::Bytes;
use std::{
    collections::HashMap,
    io::Write,
    sync::Mutex,
    time::{Duration, Instant},
};

const MAX_STALE: Duration = Duration::from_secs(600);
const FRESH: Duration = Duration::from_secs(5);
const REBUILD_WAIT: Duration = Duration::from_millis(200);
const COLD_WAIT: Duration = Duration::from_secs(3);
const MAX_IDLE_ENTRIES: usize = 128;
const MAX_IDLE_BYTES: usize = 256 << 20;

type Failure = (StatusCode, Value);

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Wait {
    Held,
    Bounded,
    Fresh,
}

#[derive(Debug)]
pub(super) struct Ready {
    pub tag: String,
    pub gzip: Bytes,
}

impl Ready {
    pub fn new(tag: String, raw: Vec<u8>, level: flate2::Compression) -> Result<Self, Failure> {
        let mut encoder = flate2::write::GzEncoder::new(Vec::with_capacity(raw.len() / 4), level);
        let gzip = encoder
            .write_all(&raw)
            .and_then(|()| encoder.finish())
            .map_err(|e| {
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    json!({"error": e.to_string()}),
                )
            })?;
        Ok(Self {
            tag,
            gzip: gzip.into(),
        })
    }

    pub fn raw(&self) -> std::io::Result<Vec<u8>> {
        use std::io::Read;
        let mut raw = Vec::with_capacity(self.gzip.len() * 4);
        flate2::read::GzDecoder::new(&self.gzip[..]).read_to_end(&mut raw)?;
        Ok(raw)
    }

    fn size(&self) -> usize {
        self.gzip.len()
    }
}

struct Source {
    name: String,
    revision: Box<dyn Fn() -> Option<i64> + Send + Sync>,
    build: Box<Build>,
}

type Build = dyn Fn(Option<&str>) -> Built + Send + Sync;
type Built = Result<Option<Ready>, Failure>;

struct Held {
    revision: Option<i64>,
    made: Instant,
    at: Instant,
    answer: Arc<Ready>,
    covers: u64,
}

struct Flight {
    covers: u64,
    revision: Option<i64>,
}

struct Slot {
    held: Option<Held>,
    flight: Option<Flight>,
    requested: u64,
    finished: u64,
    failure: Option<(u64, Failure)>,
    complained: Option<String>,
    waiters: usize,
    used: Instant,
    done: tokio::sync::watch::Sender<u64>,
}

impl Slot {
    fn new() -> Self {
        Self {
            held: None,
            flight: None,
            requested: 0,
            finished: 0,
            failure: None,
            complained: None,
            waiters: 0,
            used: Instant::now(),
            done: tokio::sync::watch::channel(0).0,
        }
    }

    fn outcome(&self, ticket: u64) -> Result<Arc<Ready>, Failure> {
        match (&self.held, &self.failure) {
            (Some(held), _) if held.covers >= ticket => Ok(held.answer.clone()),
            (_, Some((covers, failure))) if *covers >= ticket => Err(failure.clone()),
            _ => Err((
                StatusCode::INTERNAL_SERVER_ERROR,
                json!({"error": "the view build ended without an answer"}),
            )),
        }
    }

    fn finish(&mut self, name: &str, covers: u64, revision: Option<i64>, built: Built) {
        let now = Instant::now();
        let failure = match (built, &mut self.held) {
            (Ok(Some(ready)), held) => {
                *held = Some(Held {
                    revision,
                    made: now,
                    at: now,
                    answer: Arc::new(ready),
                    covers,
                });
                None
            }
            (Ok(None), Some(held)) => {
                (held.revision, held.at, held.covers) = (revision, now, covers);
                None
            }
            (Ok(None), None) => Some((
                StatusCode::INTERNAL_SERVER_ERROR,
                json!({"error": "no held answer to renew"}),
            )),
            (Err(failure), _) => Some(failure),
        };
        let error = failure.as_ref().map(|(_, body)| body["error"].to_string());
        if error != self.complained {
            match &error {
                Some(error) => eprintln!(
                    "Agent Company could not rebuild {name}: {error}. Readers get an answer made in the last ten minutes, or this error."
                ),
                None => eprintln!("Agent Company rebuilt {name} again."),
            }
            self.complained = error;
        }
        self.failure = failure.map(|failure| (covers, failure));
        self.finished = covers;
        self.flight = None;
    }

    fn idle(&self) -> bool {
        self.flight.is_none() && self.requested == self.finished && self.waiters == 0
    }

    fn size(&self) -> usize {
        self.held.as_ref().map_or(0, |held| held.answer.size())
    }
}

struct Inner {
    slots: Mutex<HashMap<String, Slot>>,
    wait: Duration,
    cold: Duration,
    expiry: Duration,
    entries: usize,
    bytes: usize,
}

pub(super) struct Views(Arc<Inner>);

impl Default for Views {
    fn default() -> Self {
        Self::with_limits(REBUILD_WAIT, MAX_STALE, MAX_IDLE_ENTRIES, MAX_IDLE_BYTES)
    }
}

fn lock(inner: &Inner) -> std::sync::MutexGuard<'_, HashMap<String, Slot>> {
    inner.slots.lock().unwrap_or_else(|e| e.into_inner())
}

fn trim(inner: &Inner, slots: &mut HashMap<String, Slot>) {
    let expired: Vec<String> = slots
        .iter()
        .filter(|(_, slot)| {
            slot.idle()
                && slot.complained.is_none()
                && slot
                    .held
                    .as_ref()
                    .is_none_or(|held| held.at.elapsed() >= inner.expiry)
        })
        .map(|(key, _)| key.clone())
        .collect();
    for key in expired {
        slots.remove(&key);
    }
    let mut idle: Vec<(Instant, String, usize)> = slots
        .iter()
        .filter(|(_, slot)| slot.idle())
        .map(|(key, slot)| (slot.used, key.clone(), slot.size()))
        .collect();
    let (mut count, mut bytes) = (idle.len(), idle.iter().map(|row| row.2).sum::<usize>());
    if count <= inner.entries && bytes <= inner.bytes {
        return;
    }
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
    let revision = (source.revision)();
    slot.flight = Some(Flight { covers, revision });
    let (inner, key, source) = (inner.clone(), key.to_owned(), source.clone());
    tokio::task::spawn_blocking(move || run(&inner, &key, &source, covers, revision));
}

fn run(
    inner: &Arc<Inner>,
    key: &str,
    source: &Arc<Source>,
    mut covers: u64,
    mut revision: Option<i64>,
) {
    loop {
        let held = lock(inner)
            .get(key)
            .and_then(|slot| slot.held.as_ref())
            .filter(|held| held.made.elapsed() < inner.expiry)
            .map(|held| held.answer.tag.clone());
        let build = std::panic::AssertUnwindSafe(|| (source.build)(held.as_deref()));
        let built = std::panic::catch_unwind(build).unwrap_or_else(|_| {
            Err((
                StatusCode::INTERNAL_SERVER_ERROR,
                json!({"error": "the view build panicked"}),
            ))
        });
        let next = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| (source.revision)()))
            .ok()
            .flatten();
        let mut slots = lock(inner);
        let Some(slot) = slots.get_mut(key) else {
            return;
        };
        slot.finish(&source.name, covers, revision, built);
        let more = slot.requested > covers;
        if more {
            covers = slot.requested;
            revision = next;
            slot.flight = Some(Flight { covers, revision });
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

impl Views {
    fn with_limits(wait: Duration, expiry: Duration, entries: usize, bytes: usize) -> Self {
        Self::with_cold(wait, COLD_WAIT, expiry, entries, bytes)
    }

    fn with_cold(
        wait: Duration,
        cold: Duration,
        expiry: Duration,
        entries: usize,
        bytes: usize,
    ) -> Self {
        Self(Arc::new(Inner {
            slots: Mutex::default(),
            wait,
            cold,
            expiry,
            entries,
            bytes,
        }))
    }

    async fn read(
        &self,
        key: &str,
        seen: Option<i64>,
        source: Arc<Source>,
        patience: Wait,
    ) -> Result<(Arc<Ready>, bool), Failure> {
        let inner = &self.0;
        let (ticket, mut changed, stale) =
            {
                let mut slots = lock(inner);
                if !slots.contains_key(key) {
                    trim(inner, &mut slots);
                }
                let slot = slots.entry(key.to_owned()).or_insert_with(Slot::new);
                slot.used = Instant::now();
                if let Some(held) = slot.held.as_ref().filter(|held| {
                    seen.is_some() && held.revision == seen && held.at.elapsed() < FRESH
                }) {
                    return Ok((held.answer.clone(), false));
                }
                let stale = slot
                    .held
                    .as_ref()
                    .filter(|held| patience != Wait::Fresh && held.at.elapsed() < inner.expiry)
                    .map(|held| held.answer.clone());
                let ticket = match &slot.flight {
                    Some(flight) if seen.is_some() && flight.revision >= seen => flight.covers,
                    _ => {
                        slot.requested += 1;
                        slot.requested
                    }
                };
                if slot.flight.is_none() {
                    start(inner, key, &source, slot, ticket);
                }
                slot.waiters += 1;
                (ticket, slot.done.subscribe(), stale)
            };
        let _waiting = Waiting { inner, key };
        let wait = async {
            loop {
                {
                    let slots = lock(inner);
                    if let Some(slot) = slots.get(key).filter(|slot| slot.finished >= ticket) {
                        return slot.outcome(ticket);
                    }
                }
                if changed.changed().await.is_err() {
                    return Err((
                        StatusCode::INTERNAL_SERVER_ERROR,
                        json!({"error": "the view entry was dropped"}),
                    ));
                }
            }
        };
        match stale {
            Some(held) => Ok(tokio::time::timeout(inner.wait, wait)
                .await
                .ok()
                .and_then(Result::ok)
                .map_or((held, true), |answer| (answer, false))),
            None if patience == Wait::Bounded => tokio::time::timeout(inner.cold, wait)
                .await
                .unwrap_or_else(|_| Err(still_building()))
                .map(|answer| (answer, false)),
            None => wait.await.map(|answer| (answer, false)),
        }
    }
}

fn still_building() -> Failure {
    (
        StatusCode::SERVICE_UNAVAILABLE,
        json!({"building": true, "error": "The board is still being prepared; it is read again shortly."}),
    )
}

pub(super) fn building(status: StatusCode, body: &Value) -> bool {
    status == StatusCode::SERVICE_UNAVAILABLE && body["building"] == true
}

pub(super) fn ready(
    app: &Arc<App>,
    actor: &Actor,
    selection: &Selection,
    kind: &str,
    screen: &ScreenHeaders,
    from: From<'_>,
) -> crate::workspace::Result<Option<Ready>> {
    let (fast, small) = (flate2::Compression::fast(), flate2::Compression::default());
    let (tag, raw, level) = match build(app, actor, selection, kind, None, screen, from)? {
        Prepared::Json { tag, value } => (tag, serde_json::to_vec(&value)?, small),
        Prepared::Bytes { tag, body } => (tag, body, fast),
        Prepared::NotModified { .. } => return Ok(None),
    };
    Ready::new(tag, raw, level)
        .map(Some)
        .map_err(|(_, body)| body.to_string().into())
}

pub(super) async fn read(
    app: &Arc<App>,
    actor: &Actor,
    selection: &Selection,
    kind: &'static str,
    screen: Option<ScreenHeaders>,
    patience: Wait,
) -> std::result::Result<(Arc<Ready>, bool), (StatusCode, Json<Value>)> {
    let screen = screen.unwrap_or_default();
    let key = format!("{:?}{}{kind}{}", app.started, actor.0, screen.key());
    let seen = app.revision();
    let source = {
        let (app, actor, selection) = (app.clone(), actor.clone(), selection.clone());
        let revision = app.clone();
        Arc::new(Source {
            name: format!("the {kind} view of {}", actor.0),
            revision: Box::new(move || revision.revision()),
            build: Box::new(move |held| {
                let from = held.map_or(From::Store, From::Unless);
                ready(&app, &actor, &selection, kind, &screen, from)
                    .map_err(|e| super::failure(e.as_ref()))
            }),
        })
    };
    app.views
        .read(&key, seen, source, patience)
        .await
        .map_err(|(status, body)| (status, Json(body)))
}

#[cfg(test)]
#[path = "views_tests.rs"]
mod tests;
