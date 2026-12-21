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
            .read("cold", Some(1), slow.source.clone(), true)
            .await
            .unwrap_err();
        assert!(building(status, &body), "{status} {body}");
        assert!(started.elapsed() < Duration::from_secs(2));
        let (v, s) = (views.clone(), slow.source.clone());
        let waiting = tokio::spawn(async move { v.read("cold", Some(1), s, false).await });
        slow.release.send(()).unwrap();
        assert_eq!(state(&waiting.await.unwrap().unwrap()), 1);
        assert_eq!(
            state(
                &views
                    .read("cold", Some(1), slow.source.clone(), true)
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
            .read("failing", Some(1), failing, true)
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
            .read("k", Some(1), quick.source.clone(), false)
            .await
            .unwrap();
        assert!(!stale);
        store.store(2, Ordering::SeqCst);
        let slow = gated(&store, true);
        let (held, stale) = views
            .read("k", Some(2), slow.source.clone(), true)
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
            .read("k", Some(2), slow.source.clone(), true)
            .await
            .unwrap();
        assert_eq!((state(&current), stale), (2, false));
    });
}
