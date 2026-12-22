//! The answers of the board's own reads, kept built. A read checks the held answer against the
//! store and builds only when its tag has changed; the build runs outside the request, so a
//! reader that leaves never restarts it.
use super::state::{Selection, build};
use super::{Actor, App, Arc, IntoResponse, Json, Response, StatusCode, Value, json};
use axum::body::Bytes;
use std::{
    collections::{HashMap, HashSet},
    io::{BufWriter, Read},
    sync::Mutex,
    time::{Duration, Instant},
};

/// An answer nobody has confirmed for this long is not shown again.
const MAX_STALE: Duration = Duration::from_secs(600);
const REBUILD_WAIT: Duration = Duration::from_millis(100);
/// A reader that already shows the held answer gains nothing from it, so it waits for the next.
const DRAWN_WAIT: Duration = Duration::from_secs(2);
const MAX_IDLE_ENTRIES: usize = 128;
const MAX_IDLE_BYTES: usize = 128 << 20;
const WARM_EVERY: Duration = Duration::from_secs(60);

type Failure = (StatusCode, Value);

fn broken(error: impl std::fmt::Display) -> Failure {
    let body = json!({"error": error.to_string()});
    (StatusCode::INTERNAL_SERVER_ERROR, body)
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Wait {
    /// Take the held answer when the build is slow.
    Held,
    /// Take only what was checked after this request arrived.
    Fresh,
}

#[derive(Debug)]
pub(super) struct Ready {
    pub tag: String,
    pub gzip: Bytes,
    /// The conversations and questions it names.
    names: HashSet<String>,
}

impl Ready {
    fn new(tag: String, value: &Value) -> crate::workspace::Result<Self> {
        let encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
        let mut encoder = BufWriter::new(encoder);
        serde_json::to_writer(&mut encoder, value)?;
        let gzip = encoder.into_inner().map_err(|e| e.into_error())?.finish()?;
        let rows = ["threads", "questions"]
            .iter()
            .filter_map(|rows| value[rows].as_array());
        let names = rows.flatten().filter_map(|row| row["id"].as_str());
        Ok(Self {
            tag,
            gzip: gzip.into(),
            names: names.map(str::to_owned).collect(),
        })
    }

    fn raw(&self) -> std::io::Result<Vec<u8>> {
        let mut raw = Vec::with_capacity(self.gzip.len() * 4);
        flate2::read::GzDecoder::new(&self.gzip[..]).read_to_end(&mut raw)?;
        Ok(raw)
    }
}

/// Builds the answer, or `None` when the given tag still names the current state.
type Build = dyn Fn(Option<&str>) -> Result<Option<Ready>, Failure> + Send + Sync;

struct Source {
    revision: Box<dyn Fn() -> Option<i64> + Send + Sync>,
    build: Box<Build>,
}

struct Held {
    /// When the check that last confirmed this answer began and ended.
    began: Instant,
    at: Instant,
    answer: Arc<Ready>,
    covers: u64,
}

struct Flight {
    covers: u64,
    began: Instant,
    revision: Option<i64>,
}

struct Slot {
    held: Option<Held>,
    /// The build in progress, and at most one more that a reader's own write called for.
    flights: Vec<Flight>,
    requested: u64,
    finished: u64,
    failure: Option<(u64, Failure)>,
    waiters: usize,
    used: Instant,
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

    /// The held answer, unless it predates the reader's own write, went unconfirmed for too
    /// long, or a later build failed or has run for a twentieth of that.
    fn usable(&self, floor: Option<Instant>, expiry: Duration) -> Option<&Arc<Ready>> {
        let hung = |flight: &Flight| flight.began.elapsed() >= expiry / 20;
        if self.flights.iter().any(hung) {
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
    /// When each identity's latest write ended.
    writes: Mutex<HashMap<String, Instant>>,
    wake: tokio::sync::Notify,
    wait: Duration,
    drawn: Duration,
    expiry: Duration,
    entries: usize,
    bytes: usize,
}

pub(super) struct Views(Arc<Inner>);

impl Default for Views {
    fn default() -> Self {
        // Tests choose the wait, so that how quick a build is decides nothing.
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

/// A request that arrives during a build it cannot use is covered by the next one. Only a build
/// that covers more than the entry already has is kept, so an older one never replaces a newer.
fn run(inner: &Inner, key: &str, source: &Source, mut covers: u64, mut began: Instant) {
    loop {
        let known = lock(inner)
            .get(key)
            .and_then(|slot| slot.held.as_ref().map(|held| held.answer.clone()));
        let guarded = std::panic::AssertUnwindSafe(|| {
            (source.build)(known.as_deref().map(|held| held.tag.as_str()))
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
            Ok(Some(ready)) => Ok(Arc::new(ready)),
            Ok(None) => known.ok_or_else(|| broken("the view build ended without an answer")),
            Err(failure) => Err(failure),
        };
        slot.flights.retain(|flight| flight.covers != covers);
        if covers > slot.finished {
            slot.finished = covers;
            match answer {
                Ok(answer) => {
                    slot.held = Some(Held {
                        began,
                        at: Instant::now(),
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

/// Who reads: the identity whose writes the answer must hold, and the tag it already shows.
struct Reader<'a> {
    actor: &'a str,
    known: Option<&'a str>,
    /// The entry whose names this reader can follow here: a held answer must have them all.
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
            expiry,
            entries,
            bytes,
        }))
    }

    /// Record that a write by `actor` has ended: no answer checked before now is theirs to read.
    pub(super) fn wrote(&self, actor: &str) {
        let mut writes = self.0.writes.lock().unwrap_or_else(|e| e.into_inner());
        // No answer outlives its expiry by a whole one more, so older writes decide nothing.
        writes.retain(|_, at| at.elapsed() < 2 * self.0.expiry);
        writes.insert(actor.to_owned(), Instant::now());
    }

    /// Tell `actor` of something: from now on only answers that can hold it are theirs to read,
    /// and the kept ones are built again at once.
    pub(super) fn announce(&self, actor: &str) {
        self.wrote(actor);
        self.0.wake.notify_one();
    }

    /// The answer, and whether the store has moved on since it was built.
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
        let shown = |answer: &Ready| known.is_some_and(|known| known.contains(&answer.tag));
        let follows = |slots: &HashMap<String, Slot>, held: &Ready| {
            let shown = after.and_then(|key| slots.get(key)?.held.as_ref());
            shown.is_none_or(|shown| shown.answer.names.is_subset(&held.names))
        };
        let (ticket, mut changed, drawn) = {
            let mut slots = lock(inner);
            let slot = slots.entry(key.to_owned()).or_insert_with(Slot::new);
            let covering = slot.flights.iter().find(|flight| {
                patience == Wait::Held
                    && seen.is_some()
                    && flight.revision >= seen
                    && Some(flight.began) >= floor
            });
            let ticket = covering.map_or(slot.requested + 1, |flight| flight.covers);
            if covering.is_none() {
                slot.requested = ticket;
                // A writer waits for one build, not for the rest of an older one as well.
                let outrun = slot.flights.len() == 1 && Some(slot.flights[0].began) < floor;
                if slot.flights.is_empty() || outrun {
                    start(inner, key, &source, slot, ticket);
                }
            }
            slot.waiters += 1;
            let done = slot.done.subscribe();
            let drawn = slots[key].usable(floor, inner.expiry);
            let drawn = drawn.is_some_and(|held| shown(held) && follows(&slots, held));
            (ticket, done, drawn)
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
                        && (late || (drawn && !shown(held)))
                        && follows(&slots, held)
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
    // A page opened from its first view reads the board next.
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

/// Keep the commander's two opening views built while nobody looks, so that opening the board
/// after a long absence waits for no build. Slow builds stretch the interval to stay a small load.
pub(super) async fn keep_open(app: Arc<App>) {
    let commander = Actor("commander".into());
    loop {
        let began = Instant::now();
        for kind in ["first", "board"] {
            // A failure stays in the entry, where the next reader is told of it.
            let _ = read(&app, &commander, kind, None, Wait::Fresh).await;
        }
        let rest = WARM_EVERY.max(10 * began.elapsed());
        let _ = tokio::time::timeout(rest, app.views.0.wake.notified()).await;
    }
}

fn takes_gzip(headers: &axum::http::HeaderMap) -> bool {
    headers
        .get_all("accept-encoding")
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(','))
        .any(|coding| {
            let mut parts = coding.split(';').map(str::trim);
            parts
                .next()
                .is_some_and(|name| name.eq_ignore_ascii_case("gzip"))
                && parts
                    .filter_map(|param| param.strip_prefix("q=")?.parse::<f32>().ok())
                    .all(|q| q > 0.0)
        })
}

pub(super) async fn respond(
    ready: Arc<Ready>,
    known: Option<&str>,
    headers: &axum::http::HeaderMap,
) -> Result<Response, Failure> {
    let tag = [("etag", ready.tag.clone()), ("vary", "AC-View".into())];
    if known.is_some_and(|known| known.contains(&ready.tag)) {
        return Ok((StatusCode::NOT_MODIFIED, tag).into_response());
    }
    let json = [("content-type", "application/json")];
    if takes_gzip(headers) {
        let mut response = (tag, json, ready.gzip.clone()).into_response();
        let fields = response.headers_mut();
        fields.insert("content-encoding", "gzip".parse().map_err(broken)?);
        fields.append("vary", "accept-encoding".parse().map_err(broken)?);
        return Ok(response);
    }
    // The compression layer answers any other coding, or refuses it, as for every other read.
    let raw = tokio::task::spawn_blocking(move || ready.raw())
        .await
        .map_err(broken)?
        .map_err(broken)?;
    Ok((tag, json, raw).into_response())
}

/// The refusal as the other reads give it.
pub(super) fn refuse((status, body): Failure) -> (StatusCode, Json<Value>) {
    (status, Json(body))
}

#[cfg(test)]
#[path = "views_tests.rs"]
mod tests;
