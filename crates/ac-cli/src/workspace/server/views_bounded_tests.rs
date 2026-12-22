use super::*;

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
            .read("cold", Some(1), slow.source.clone(), Wait::Bounded)
            .await
            .unwrap_err();
        assert!(building(status, &body), "{status} {body}");
        assert!(started.elapsed() < Duration::from_secs(2));
        let (v, s) = (views.clone(), slow.source.clone());
        let waiting = tokio::spawn(async move { v.read("cold", Some(1), s, Wait::Held).await });
        slow.release.send(()).unwrap();
        assert_eq!(state(&waiting.await.unwrap().unwrap()), 1);
        assert_eq!(
            state(
                &views
                    .read("cold", Some(1), slow.source.clone(), Wait::Bounded)
                    .await
                    .unwrap()
            ),
            1
        );
        assert_eq!(slow.started.load(Ordering::SeqCst), 1);
        let failing = Arc::new(Source {
            name: "a view".into(),
            revision: Box::new(|| Some(1)),
            build: Box::new(|_| Err((StatusCode::SERVICE_UNAVAILABLE, json!({"error": "busy"})))),
        });
        let (status, body) = views
            .read("failing", Some(1), failing, Wait::Bounded)
            .await
            .unwrap_err();
        assert!(!building(status, &body));
    });
}

#[test]
fn an_answer_older_than_the_journal_is_marked_stale() {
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
        let (_, stale) = views
            .read("k", Some(1), quick.source.clone(), Wait::Held)
            .await
            .unwrap();
        assert!(!stale);
        store.store(2, Ordering::SeqCst);
        let slow = gated(&store, true);
        let (held, stale) = views
            .read("k", Some(2), slow.source.clone(), Wait::Bounded)
            .await
            .unwrap();
        assert_eq!((state(&held), stale), (1, true));
        slow.release.send(()).unwrap();
        until(|| {
            lock(&views.0)
                .get("k")
                .is_some_and(|slot| slot.flight.is_none())
        })
        .await;
        let (current, stale) = views
            .read("k", Some(2), slow.source.clone(), Wait::Bounded)
            .await
            .unwrap();
        assert_eq!((state(&current), stale), (2, false));
    });
}

#[test]
fn a_fresh_read_waits_for_its_change_where_another_read_takes_the_held_answer() {
    runtime().block_on(async {
        let store = Arc::new(AtomicI64::new(1));
        let views = views(Duration::from_millis(20), MAX_STALE);
        let look = gated(&store, true);
        look.release.send(()).unwrap();
        views
            .read("look", Some(1), look.source.clone(), Wait::Fresh)
            .await
            .unwrap();
        store.store(2, Ordering::SeqCst);
        let (held, stale) = views
            .read("look", Some(2), look.source.clone(), Wait::Held)
            .await
            .unwrap();
        assert_eq!((state(&held), stale), (1, true));
        let (v, s) = (views.clone(), look.source.clone());
        let fresh = tokio::spawn(async move { v.read("look", Some(2), s, Wait::Fresh).await });
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert!(!fresh.is_finished());
        look.release.send(()).unwrap();
        let (answer, stale) = fresh.await.unwrap().unwrap();
        assert_eq!((state(&answer), stale), (2, false));
        assert_eq!(look.started.load(Ordering::SeqCst), 2);
    });
}

fn tagged(state: &Arc<AtomicI64>) -> (Arc<Source>, Arc<AtomicUsize>) {
    let (state, made) = (state.clone(), Arc::new(AtomicUsize::new(0)));
    let count = made.clone();
    let source = Arc::new(Source {
        name: "a view".into(),
        revision: Box::new(|| None),
        build: Box::new(move |held| {
            let now = state.load(Ordering::SeqCst);
            if now < 0 {
                return Err((StatusCode::CONFLICT, json!({"error": "damaged"})));
            }
            let ready = answer(now, 0);
            if held == Some(ready.tag.as_str()) {
                return Ok(None);
            }
            count.fetch_add(1, Ordering::SeqCst);
            Ok(Some(ready))
        }),
    });
    (source, made)
}

#[test]
fn an_unchanged_view_is_renewed_without_another_build_until_it_is_ten_minutes_old() {
    runtime().block_on(async {
        let outside = Arc::new(AtomicI64::new(1));
        let (source, made) = tagged(&outside);
        let views = views(Duration::ZERO, MAX_STALE);
        let read = || views.read("k", None, source.clone(), Wait::Fresh);
        for _ in 0..20 {
            assert_eq!(state(&read().await.unwrap()), 1);
        }
        assert_eq!(made.load(Ordering::SeqCst), 1);
        outside.store(2, Ordering::SeqCst);
        assert_eq!(state(&read().await.unwrap()), 2);
        assert_eq!(made.load(Ordering::SeqCst), 2);
        lock(&views.0)
            .get_mut("k")
            .unwrap()
            .held
            .as_mut()
            .unwrap()
            .made -= MAX_STALE;
        assert_eq!(state(&read().await.unwrap()), 2);
        assert_eq!(made.load(Ordering::SeqCst), 3, "clock text is made again");
    });
}

#[test]
fn a_rebuild_that_keeps_failing_is_said_once_and_its_recovery_too() {
    runtime().block_on(async {
        let outside = Arc::new(AtomicI64::new(1));
        let (source, _) = tagged(&outside);
        let views = views(Duration::from_secs(5), MAX_STALE);
        let read = |patience| views.read("k", None, source.clone(), patience);
        let said = || lock(&views.0).get("k").unwrap().complained.clone();
        read(Wait::Held).await.unwrap();
        assert_eq!(said(), None);
        outside.store(-1, Ordering::SeqCst);
        assert!(read(Wait::Held).await.unwrap().1);
        assert_eq!(said().as_deref(), Some("\"damaged\""));
        assert!(read(Wait::Fresh).await.is_err());
        lock(&views.0).get_mut("k").unwrap().held = None;
        trim(&views.0, &mut lock(&views.0));
        assert!(said().is_some(), "a poll after expiry would say it again");
        outside.store(1, Ordering::SeqCst);
        read(Wait::Fresh).await.unwrap();
        assert_eq!(said(), None);
    });
}
