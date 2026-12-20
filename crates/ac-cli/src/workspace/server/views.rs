use super::state::{Selection, build};
use super::{Actor, App, Arc, Json, StatusCode, Value, json};
use std::{
    collections::HashMap,
    sync::Mutex,
    time::{Duration, Instant},
};

const MAX_STALE: Duration = Duration::from_secs(600);
const FRESH: Duration = Duration::from_secs(5);
const REBUILD_WAIT: Duration = Duration::from_millis(200);

type Failure = (StatusCode, Value);

/// What one entry is built from: the journal revision to tag it with and the build itself.
struct Source {
    revision: Box<dyn Fn() -> Option<i64> + Send + Sync>,
    build: Box<dyn Fn() -> Result<Value, Failure> + Send + Sync>,
}

struct Held {
    revision: Option<i64>,
    at: Instant,
    answer: Arc<Value>,
    covers: u64,
}

struct Flight {
    covers: u64,
    revision: Option<i64>,
}

/// One reader's and view's entry. At most one build runs for it, and only that build publishes,
/// so an older build can never replace a newer answer. A read takes a number and waits for the
/// build covering it, never for another entry's build.
struct Slot {
    held: Option<Held>,
    flight: Option<Flight>,
    requested: u64,
    finished: u64,
    failure: Option<(u64, Failure)>,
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
            done: tokio::sync::watch::channel(0).0,
        }
    }

    fn outcome(&self, ticket: u64) -> Result<Arc<Value>, Failure> {
        match (&self.held, &self.failure) {
            (Some(held), _) if held.covers >= ticket => Ok(held.answer.clone()),
            (_, Some((covers, failure))) if *covers >= ticket => Err(failure.clone()),
            _ => Err((
                StatusCode::INTERNAL_SERVER_ERROR,
                json!({"error": "the view build ended without an answer"}),
            )),
        }
    }
}

struct Inner {
    slots: Mutex<HashMap<String, Slot>>,
    wait: Duration,
}

pub(super) struct Views(Arc<Inner>);

impl Default for Views {
    fn default() -> Self {
        Self::with_wait(REBUILD_WAIT)
    }
}

fn lock(inner: &Inner) -> std::sync::MutexGuard<'_, HashMap<String, Slot>> {
    inner.slots.lock().unwrap_or_else(|e| e.into_inner())
}

/// Starts the build for tickets up to `covers`; the caller holds the slots lock.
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
        let built = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| (source.build)()))
            .unwrap_or_else(|_| {
                Err((
                    StatusCode::INTERNAL_SERVER_ERROR,
                    json!({"error": "the view build panicked"}),
                ))
            });
        let mut slots = lock(inner);
        let Some(slot) = slots.get_mut(key) else {
            return;
        };
        match built {
            Ok(value) => {
                slot.held = Some(Held {
                    revision,
                    at: Instant::now(),
                    answer: Arc::new(value),
                    covers,
                })
            }
            Err(failure) => slot.failure = Some((covers, failure)),
        }
        slot.finished = covers;
        slot.flight = None;
        let more = slot.requested > covers;
        if more {
            covers = slot.requested;
            revision = (source.revision)();
            slot.flight = Some(Flight { covers, revision });
        }
        slot.done.send_modify(|count| *count += 1);
        if !more {
            return;
        }
    }
}

impl Views {
    fn with_wait(wait: Duration) -> Self {
        Self(Arc::new(Inner {
            slots: Mutex::default(),
            wait,
        }))
    }

    /// The answer for `key` as of the reader's journal revision `seen`: a current one as it is,
    /// else the build started for this read; a slightly stale answer is served when that build
    /// does not finish within the wait, and a missing or expired one waits for it.
    async fn read(
        &self,
        key: &str,
        seen: Option<i64>,
        source: Arc<Source>,
    ) -> Result<Arc<Value>, Failure> {
        let inner = &self.0;
        let (ticket, mut changed, stale) = {
            let mut slots = lock(inner);
            let slot = slots.entry(key.to_owned()).or_insert_with(Slot::new);
            if let Some(held) = &slot.held {
                if seen.is_some() && held.revision == seen && held.at.elapsed() < FRESH {
                    return Ok(held.answer.clone());
                }
            }
            let stale = slot
                .held
                .as_ref()
                .filter(|held| held.at.elapsed() < MAX_STALE)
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
            (ticket, slot.done.subscribe(), stale)
        };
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
                .unwrap_or(held)),
            None => wait.await,
        }
    }
}

fn answer(held: &Value, known: Option<&axum::http::HeaderValue>) -> Value {
    let tag = held["tag"].as_str().unwrap_or_default();
    if known.is_some_and(|k| k.to_str().is_ok_and(|k| k.contains(tag))) {
        json!({"tag": tag})
    } else {
        held.clone()
    }
}

pub(super) async fn read(
    app: &Arc<App>,
    actor: &Actor,
    selection: &Selection,
    kind: &'static str,
    known: Option<axum::http::HeaderValue>,
) -> std::result::Result<Value, (StatusCode, Json<Value>)> {
    let key = format!("{:?}{}{kind}", app.started, actor.0);
    let seen = app.revision();
    let source = {
        let (app, actor, selection) = (app.clone(), actor.clone(), selection.clone());
        let revision = app.clone();
        Arc::new(Source {
            revision: Box::new(move || revision.revision()),
            build: Box::new(move || {
                build(&app, &actor, &selection, kind, None).map_err(|e| super::failure(e.as_ref()))
            }),
        })
    };
    match app.views.read(&key, seen, source).await {
        Ok(held) => Ok(answer(&held, known.as_ref())),
        Err((status, body)) => Err((status, Json(body))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{
        atomic::{AtomicI64, AtomicUsize, Ordering},
        mpsc,
    };

    #[test]
    fn a_held_answer_is_replaced_by_its_tag_only_for_the_reader_who_has_it() {
        let held = json!({"tag": "\"a\"", "view": {"rows": 1}});
        let known = axum::http::HeaderValue::from_static("\"a\"");
        assert_eq!(answer(&held, Some(&known)), json!({"tag": "\"a\""}));
        let other = axum::http::HeaderValue::from_static("\"b\"");
        assert_eq!(answer(&held, Some(&other)), held);
        assert_eq!(answer(&held, None), held);
    }

    /// A view whose builds are held until the test lets each one go. A build reads the store
    /// state when it starts, as the real build reads the journal, and answers with it.
    struct Gated {
        source: Arc<Source>,
        release: mpsc::Sender<()>,
        started: Arc<AtomicUsize>,
    }

    fn gated(store: &Arc<AtomicI64>, gate: bool) -> Gated {
        let (release, wait) = mpsc::channel::<()>();
        let (wait, started) = (Mutex::new(wait), Arc::new(AtomicUsize::new(0)));
        let (revision, builder, count) = (store.clone(), store.clone(), started.clone());
        let source = Arc::new(Source {
            revision: Box::new(move || Some(revision.load(Ordering::SeqCst))),
            build: Box::new(move || {
                let state = builder.load(Ordering::SeqCst);
                count.fetch_add(1, Ordering::SeqCst);
                if gate {
                    wait.lock().unwrap().recv().unwrap();
                }
                Ok(json!({"tag": format!("\"{state}\""), "state": state}))
            }),
        });
        Gated {
            source,
            release,
            started,
        }
    }

    fn runtime() -> tokio::runtime::Runtime {
        tokio::runtime::Builder::new_multi_thread()
            .enable_time()
            .build()
            .unwrap()
    }

    fn state(answer: &Arc<Value>) -> i64 {
        answer["state"].as_i64().unwrap()
    }

    async fn until(mut done: impl FnMut() -> bool) {
        for _ in 0..2000 {
            if done() {
                return;
            }
            tokio::time::sleep(Duration::from_millis(2)).await;
        }
        panic!("the condition did not hold within four seconds");
    }

    #[test]
    fn a_read_waits_for_its_own_view_and_not_for_one_that_finished_first() {
        runtime().block_on(async {
            let store = Arc::new(AtomicI64::new(1));
            let views = Arc::new(Views::with_wait(Duration::from_secs(60)));
            let (first, look) = (gated(&store, true), gated(&store, true));
            for view in [&first, &look] {
                view.release.send(()).unwrap();
            }
            let old = views
                .read("first", Some(1), first.source.clone())
                .await
                .unwrap();
            views
                .read("look", Some(1), look.source.clone())
                .await
                .unwrap();
            assert_eq!(state(&old), 1);

            store.store(2, Ordering::SeqCst);
            let (v, s) = (views.clone(), first.source.clone());
            let reader = tokio::spawn(async move { v.read("first", Some(2), s).await });
            let (v, s) = (views.clone(), look.source.clone());
            let other = tokio::spawn(async move { v.read("look", Some(2), s).await });
            until(|| {
                first.started.load(Ordering::SeqCst) == 2
                    && look.started.load(Ordering::SeqCst) == 2
            })
            .await;

            look.release.send(()).unwrap();
            assert_eq!(state(&other.await.unwrap().unwrap()), 2);
            tokio::time::sleep(Duration::from_millis(50)).await;
            assert!(!reader.is_finished(), "first ended with look's build");

            first.release.send(()).unwrap();
            let fresh = reader.await.unwrap().unwrap();
            assert_eq!(state(&fresh), 2);
            let known = axum::http::HeaderValue::from_static("\"1\"");
            assert_eq!(
                answer(&fresh, Some(&known)),
                *fresh,
                "the old tag must get the new state"
            );
        });
    }

    #[test]
    fn a_delayed_older_build_never_replaces_a_newer_answer() {
        runtime().block_on(async {
            let store = Arc::new(AtomicI64::new(1));
            let views = Arc::new(Views::with_wait(Duration::from_secs(60)));
            let view = gated(&store, true);
            view.release.send(()).unwrap();
            views.read("k", Some(1), view.source.clone()).await.unwrap();

            store.store(2, Ordering::SeqCst);
            let (v, s) = (views.clone(), view.source.clone());
            let older = tokio::spawn(async move { v.read("k", Some(2), s).await });
            until(|| view.started.load(Ordering::SeqCst) == 2).await;

            store.store(3, Ordering::SeqCst);
            let (v, s) = (views.clone(), view.source.clone());
            let newer = tokio::spawn(async move { v.read("k", Some(3), s).await });
            tokio::time::sleep(Duration::from_millis(50)).await;
            assert_eq!(
                view.started.load(Ordering::SeqCst),
                2,
                "one build runs per entry"
            );

            view.release.send(()).unwrap();
            assert_eq!(state(&older.await.unwrap().unwrap()), 2);
            until(|| view.started.load(Ordering::SeqCst) == 3).await;
            assert!(
                !newer.is_finished(),
                "the read for state 3 took the build of state 2"
            );
            view.release.send(()).unwrap();
            assert_eq!(state(&newer.await.unwrap().unwrap()), 3);

            let after = views.read("k", Some(3), view.source.clone()).await.unwrap();
            assert_eq!(state(&after), 3);
            assert_eq!(view.started.load(Ordering::SeqCst), 3);
        });
    }

    #[test]
    fn cold_reads_share_one_build_and_an_expired_answer_waits_for_it() {
        runtime().block_on(async {
            let store = Arc::new(AtomicI64::new(1));
            let views = Arc::new(Views::with_wait(Duration::from_secs(60)));
            let view = gated(&store, true);
            let readers: Vec<_> = (0..4)
                .map(|_| {
                    let (v, s) = (views.clone(), view.source.clone());
                    tokio::spawn(async move { v.read("k", Some(1), s).await })
                })
                .collect();
            until(|| view.started.load(Ordering::SeqCst) == 1).await;
            tokio::time::sleep(Duration::from_millis(50)).await;
            view.release.send(()).unwrap();
            for reader in readers {
                assert_eq!(state(&reader.await.unwrap().unwrap()), 1);
            }
            assert_eq!(view.started.load(Ordering::SeqCst), 1);

            store.store(2, Ordering::SeqCst);
            let old = Instant::now() - MAX_STALE - Duration::from_secs(1);
            lock(&views.0)
                .get_mut("k")
                .unwrap()
                .held
                .as_mut()
                .unwrap()
                .at = old;
            let (v, s) = (views.clone(), view.source.clone());
            let expired = tokio::spawn(async move { v.read("k", Some(2), s).await });
            until(|| view.started.load(Ordering::SeqCst) == 2).await;
            tokio::time::sleep(Duration::from_millis(50)).await;
            assert!(!expired.is_finished(), "an expired answer was served");
            view.release.send(()).unwrap();
            assert_eq!(state(&expired.await.unwrap().unwrap()), 2);
        });
    }

    #[test]
    fn a_slow_build_serves_the_held_answer_and_a_failed_cold_build_is_reported() {
        runtime().block_on(async {
            let store = Arc::new(AtomicI64::new(1));
            let views = Arc::new(Views::with_wait(Duration::from_millis(30)));
            let view = gated(&store, true);
            view.release.send(()).unwrap();
            views.read("k", Some(1), view.source.clone()).await.unwrap();
            store.store(2, Ordering::SeqCst);
            let served = views.read("k", Some(2), view.source.clone()).await.unwrap();
            assert_eq!(
                state(&served),
                1,
                "the held answer is served when the build is slow"
            );
            view.release.send(()).unwrap();
            until(|| lock(&views.0).get("k").unwrap().finished == 2).await;
            let next = views.read("k", Some(2), view.source.clone()).await.unwrap();
            assert_eq!(state(&next), 2);

            let failing = Arc::new(Source {
                revision: Box::new(|| Some(1)),
                build: Box::new(|| {
                    Err((StatusCode::SERVICE_UNAVAILABLE, json!({"error": "busy"})))
                }),
            });
            let error = views.read("cold", Some(1), failing).await.unwrap_err();
            assert_eq!(error.0, StatusCode::SERVICE_UNAVAILABLE);
        });
    }
}
