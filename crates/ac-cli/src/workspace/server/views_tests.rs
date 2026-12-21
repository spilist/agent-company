use super::*;
use std::sync::{
    atomic::{AtomicI64, AtomicUsize, Ordering},
    mpsc,
};

struct Gated {
    source: Arc<Source>,
    release: mpsc::Sender<()>,
    started: Arc<AtomicUsize>,
}

static NOISE: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| {
    let mut seed = 0x9e37_79b9_7f4a_7c15_u64;
    (0..64 << 10)
        .map(|_| {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            char::from(b"0123456789abcdef"[(seed >> 60) as usize])
        })
        .collect()
});

fn answer(state: i64, size: usize) -> Ready {
    let pad: String = NOISE.chars().cycle().take(size).collect();
    let raw = format!("{{\"state\":{state},\"pad\":\"{pad}\"}}").into_bytes();
    Ready::new(format!("\"{state}\""), raw).unwrap()
}

fn gated_sized(store: &Arc<AtomicI64>, gate: bool, size: usize) -> Gated {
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
            Ok(answer(state, size))
        }),
    });
    Gated {
        source,
        release,
        started,
    }
}

fn gated(store: &Arc<AtomicI64>, gate: bool) -> Gated {
    gated_sized(store, gate, 0)
}

fn views(wait: Duration, expiry: Duration) -> Arc<Views> {
    Arc::new(Views::with_limits(
        wait,
        expiry,
        MAX_IDLE_ENTRIES,
        MAX_IDLE_BYTES,
    ))
}

fn runtime() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_multi_thread()
        .enable_time()
        .build()
        .unwrap()
}

fn state(answer: &Arc<Ready>) -> i64 {
    let value: Value = serde_json::from_slice(&answer.raw().unwrap()).unwrap();
    value["state"].as_i64().unwrap()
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
fn the_held_gzip_decodes_to_the_built_bytes() {
    let mut raw = b"{\"state\":7}".to_vec();
    raw.resize(4096, b' ');
    let ready = Ready::new("\"7\"".into(), raw.clone()).unwrap();
    assert_eq!(ready.raw().unwrap(), raw);
    assert!(ready.size() < raw.len());
}

#[test]
fn a_read_waits_for_its_own_view_and_not_for_one_that_finished_first() {
    runtime().block_on(async {
        let store = Arc::new(AtomicI64::new(1));
        let views = views(Duration::from_secs(60), MAX_STALE);
        let (first, look) = (gated(&store, true), gated(&store, true));
        for view in [&first, &look] {
            view.release.send(()).unwrap();
        }
        let old = views
            .read("first", Some(1), first.source.clone(), false, false)
            .await
            .unwrap();
        views
            .read("look", Some(1), look.source.clone(), false, false)
            .await
            .unwrap();
        assert_eq!(state(&old), 1);

        store.store(2, Ordering::SeqCst);
        let (v, s) = (views.clone(), first.source.clone());
        let reader = tokio::spawn(async move { v.read("first", Some(2), s, false, false).await });
        let (v, s) = (views.clone(), look.source.clone());
        let other = tokio::spawn(async move { v.read("look", Some(2), s, false, false).await });
        until(|| {
            first.started.load(Ordering::SeqCst) == 2 && look.started.load(Ordering::SeqCst) == 2
        })
        .await;

        look.release.send(()).unwrap();
        assert_eq!(state(&other.await.unwrap().unwrap()), 2);
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert!(!reader.is_finished(), "first ended with look's build");

        first.release.send(()).unwrap();
        let fresh = reader.await.unwrap().unwrap();
        assert_eq!(state(&fresh), 2);
        assert_ne!(fresh.tag, old.tag, "the old tag must get the new state");
    });
}

#[test]
fn a_delayed_older_build_never_replaces_a_newer_answer() {
    runtime().block_on(async {
        let store = Arc::new(AtomicI64::new(1));
        let views = views(Duration::from_secs(60), MAX_STALE);
        let view = gated(&store, true);
        view.release.send(()).unwrap();
        views
            .read("k", Some(1), view.source.clone(), false, false)
            .await
            .unwrap();

        store.store(2, Ordering::SeqCst);
        let (v, s) = (views.clone(), view.source.clone());
        let older = tokio::spawn(async move { v.read("k", Some(2), s, false, false).await });
        until(|| view.started.load(Ordering::SeqCst) == 2).await;

        store.store(3, Ordering::SeqCst);
        let (v, s) = (views.clone(), view.source.clone());
        let newer = tokio::spawn(async move { v.read("k", Some(3), s, false, false).await });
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

        let after = views
            .read("k", Some(3), view.source.clone(), false, false)
            .await
            .unwrap();
        assert_eq!(state(&after), 3);
        assert_eq!(view.started.load(Ordering::SeqCst), 3);
    });
}

#[test]
fn cold_reads_share_one_build_and_an_expired_answer_waits_for_it() {
    runtime().block_on(async {
        let store = Arc::new(AtomicI64::new(1));
        let views = views(Duration::from_secs(60), Duration::from_millis(100));
        let view = gated(&store, true);
        let readers: Vec<_> = (0..4)
            .map(|_| {
                let (v, s) = (views.clone(), view.source.clone());
                tokio::spawn(async move { v.read("k", Some(1), s, false, false).await })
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
        tokio::time::sleep(Duration::from_millis(150)).await;
        let (v, s) = (views.clone(), view.source.clone());
        let expired = tokio::spawn(async move { v.read("k", Some(2), s, false, false).await });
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
        let views = views(Duration::from_millis(30), MAX_STALE);
        let view = gated(&store, true);
        view.release.send(()).unwrap();
        views
            .read("k", Some(1), view.source.clone(), false, false)
            .await
            .unwrap();
        store.store(2, Ordering::SeqCst);
        let served = views
            .read("k", Some(2), view.source.clone(), false, false)
            .await
            .unwrap();
        assert_eq!(
            state(&served),
            1,
            "the held answer is served when the build is slow"
        );
        view.release.send(()).unwrap();
        until(|| lock(&views.0).get("k").unwrap().finished == 2).await;
        let next = views
            .read("k", Some(2), view.source.clone(), false, false)
            .await
            .unwrap();
        assert_eq!(state(&next), 2);

        let failing = Arc::new(Source {
            revision: Box::new(|| Some(1)),
            build: Box::new(|| Err((StatusCode::SERVICE_UNAVAILABLE, json!({"error": "busy"})))),
        });
        let error = views
            .read("cold", Some(1), failing, false, false)
            .await
            .unwrap_err();
        assert_eq!(error.0, StatusCode::SERVICE_UNAVAILABLE);
    });
}

fn held(views: &Views) -> (usize, usize) {
    let slots = lock(&views.0);
    (slots.len(), slots.values().map(Slot::size).sum())
}

#[test]
fn many_retired_readers_leave_at_most_the_idle_bound() {
    runtime().block_on(async {
        let store = Arc::new(AtomicI64::new(1));
        let views = Arc::new(Views::with_limits(
            Duration::from_secs(60),
            MAX_STALE,
            8,
            usize::MAX,
        ));
        let view = gated_sized(&store, false, 64 << 10);
        for reader in 0..100 {
            views
                .read(
                    &format!("retired-{reader}"),
                    Some(1),
                    view.source.clone(),
                    false,
                    false,
                )
                .await
                .unwrap();
            let (entries, _) = held(&views);
            assert!(entries <= 9, "{entries} entries held after reader {reader}");
        }
        let (entries, bytes) = held(&views);
        assert!(entries <= 8, "{entries} entries held");
        assert!(bytes <= 8 * (64 << 10), "{bytes} bytes held");
        assert!(
            lock(&views.0).contains_key("retired-99"),
            "the latest reader stays warm"
        );

        let by_bytes = Arc::new(Views::with_limits(
            Duration::from_secs(60),
            MAX_STALE,
            usize::MAX,
            192 << 10,
        ));
        for reader in 0..100 {
            by_bytes
                .read(
                    &format!("retired-{reader}"),
                    Some(1),
                    view.source.clone(),
                    false,
                    false,
                )
                .await
                .unwrap();
        }
        let (_, bytes) = held(&by_bytes);
        assert!(
            bytes <= 192 << 10,
            "{bytes} bytes held over a 192 KiB bound"
        );
    });
}

#[test]
fn active_readers_cycling_within_the_bound_build_only_on_change() {
    runtime().block_on(async {
        let store = Arc::new(AtomicI64::new(1));
        let views = views(Duration::from_secs(60), MAX_STALE);
        let view = gated(&store, false);
        for _ in 0..3 {
            for reader in 0..40 {
                views
                    .read(
                        &format!("active-{reader}"),
                        Some(1),
                        view.source.clone(),
                        false,
                        false,
                    )
                    .await
                    .unwrap();
            }
        }
        assert_eq!(
            view.started.load(Ordering::SeqCst),
            40,
            "forty active keys each built once"
        );
    });
}

#[test]
fn a_slot_with_a_waiter_or_a_build_is_never_trimmed_and_its_readers_share_one_build() {
    runtime().block_on(async {
        let store = Arc::new(AtomicI64::new(1));
        let views = Arc::new(Views::with_limits(
            Duration::from_secs(60),
            MAX_STALE,
            1,
            usize::MAX,
        ));
        let slow = gated(&store, true);
        let readers: Vec<_> = (0..4)
            .map(|_| {
                let (v, s) = (views.clone(), slow.source.clone());
                tokio::spawn(async move { v.read("slow", Some(1), s, false, false).await })
            })
            .collect();
        until(|| slow.started.load(Ordering::SeqCst) == 1).await;
        let quick = gated(&store, false);
        for reader in 0..10 {
            views
                .read(
                    &format!("other-{reader}"),
                    Some(1),
                    quick.source.clone(),
                    false,
                    false,
                )
                .await
                .unwrap();
        }
        assert!(
            lock(&views.0).contains_key("slow"),
            "an active slot was trimmed"
        );
        slow.release.send(()).unwrap();
        for reader in readers {
            assert_eq!(state(&reader.await.unwrap().unwrap()), 1);
        }
        assert_eq!(slow.started.load(Ordering::SeqCst), 1);
    });
}

#[test]
fn a_cancelled_reader_releases_its_slot() {
    runtime().block_on(async {
        let store = Arc::new(AtomicI64::new(1));
        let views = Arc::new(Views::with_limits(
            Duration::from_secs(60),
            MAX_STALE,
            0,
            usize::MAX,
        ));
        let slow = gated(&store, true);
        let (v, s) = (views.clone(), slow.source.clone());
        let reader = tokio::spawn(async move { v.read("slow", Some(1), s, false, false).await });
        until(|| slow.started.load(Ordering::SeqCst) == 1).await;
        until(|| {
            lock(&views.0)
                .get("slow")
                .is_some_and(|slot| slot.waiters == 1)
        })
        .await;
        reader.abort();
        assert!(reader.await.unwrap_err().is_cancelled());
        assert_eq!(lock(&views.0).get("slow").unwrap().waiters, 0);
        slow.release.send(()).unwrap();
        until(|| !lock(&views.0).contains_key("slow")).await;
    });
}

#[test]
fn a_bounded_cold_read_answers_building_then_the_same_build_serves_the_next_read() {
    runtime().block_on(async {
        let store = Arc::new(AtomicI64::new(1));
        let views = Arc::new(Views::with_cold(
            Duration::from_secs(60),
            Duration::from_millis(50),
            MAX_STALE,
            MAX_IDLE_ENTRIES,
            MAX_IDLE_BYTES,
        ));
        let slow = gated(&store, true);
        let started = std::time::Instant::now();
        let (status, body) = views
            .read("cold", Some(1), slow.source.clone(), true, false)
            .await
            .unwrap_err();
        assert!(building(status, &body), "{status} {body}");
        assert!(started.elapsed() < Duration::from_secs(2));
        let (v, s) = (views.clone(), slow.source.clone());
        let waiting = tokio::spawn(async move { v.read("cold", Some(1), s, false, false).await });
        slow.release.send(()).unwrap();
        assert_eq!(state(&waiting.await.unwrap().unwrap()), 1);
        assert_eq!(
            state(
                &views
                    .read("cold", Some(1), slow.source.clone(), true, false)
                    .await
                    .unwrap()
            ),
            1
        );
        assert_eq!(slow.started.load(Ordering::SeqCst), 1);
        let failing = Arc::new(Source {
            revision: Box::new(|| Some(1)),
            build: Box::new(|| Err((StatusCode::SERVICE_UNAVAILABLE, json!({"error": "busy"})))),
        });
        let (status, body) = views
            .read("failing", Some(1), failing, true, false)
            .await
            .unwrap_err();
        assert!(!building(status, &body));
    });
}

#[test]
fn a_fresh_read_never_takes_the_held_answer_of_an_older_revision() {
    runtime().block_on(async {
        let store = Arc::new(AtomicI64::new(1));
        let views = Arc::new(Views::with_cold(
            Duration::from_millis(10),
            Duration::from_millis(50),
            MAX_STALE,
            MAX_IDLE_ENTRIES,
            MAX_IDLE_BYTES,
        ));
        let quick = gated(&store, false);
        views
            .read("k", Some(1), quick.source.clone(), true, false)
            .await
            .unwrap();
        store.store(2, Ordering::SeqCst);
        let slow = gated(&store, true);
        let stale = views
            .read("k", Some(2), slow.source.clone(), true, false)
            .await
            .unwrap();
        assert_eq!(state(&stale), 1);
        let (status, body) = views
            .read("k", Some(2), slow.source.clone(), true, true)
            .await
            .unwrap_err();
        assert!(building(status, &body));
        slow.release.send(()).unwrap();
        until(|| {
            lock(&views.0)
                .get("k")
                .is_some_and(|slot| slot.flight.is_none())
        })
        .await;
        let fresh = views
            .read("k", Some(2), slow.source.clone(), true, true)
            .await
            .unwrap();
        assert_eq!(state(&fresh), 2);
    });
}
