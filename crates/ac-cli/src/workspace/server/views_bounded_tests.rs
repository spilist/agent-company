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
