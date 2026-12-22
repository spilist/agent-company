use super::*;

#[test]
fn builds_that_hang_do_not_stop_the_next_up_to_a_small_limit() {
    run_test(async {
        let fake = Fake::new(limits(Duration::ZERO, Duration::from_secs(4)), true, 0);
        let mut readers = Vec::new();
        for flights in [1, 2, 3, 4, 4] {
            fake.state.fetch_add(1, SeqCst);
            readers.push(fake.ask("k", None, Wait::Held));
            let asked = readers.len() as u64;
            until(|| {
                lock(&fake.views.0)
                    .get("k")
                    .is_some_and(|slot| slot.requested == asked)
            })
            .await;
            assert_eq!(lock(&fake.views.0)["k"].flights.len(), flights);
            tokio::time::sleep(Duration::from_millis(250)).await;
        }
        for _ in 0..5 {
            fake.free();
        }
        for reader in readers {
            reader.await.unwrap().unwrap();
        }
    });
}

#[test]
fn different_views_share_one_small_limit_of_builds_and_a_waiting_build_is_joined() {
    run_test(async {
        let fake = Fake::new(limits(LONG, MAX_STALE), true, 0);
        let most = fake.views.0.builds.available_permits();
        let ask = |n: usize| fake.ask(&format!("cold {n}"), None, Wait::Held);
        let mut readers: Vec<_> = (0..most + 4).map(ask).collect();
        until(|| lock(&fake.views.0).len() == most + 4).await;
        let queued = |slot: &&Slot| slot.flights[0].queued;
        let waiting = {
            let slots = lock(&fake.views.0);
            let mut rows = slots.iter().filter(|(_, slot)| queued(slot));
            rows.next().unwrap().0.clone()
        };
        fake.state.store(2, SeqCst);
        readers.push(fake.ask(&waiting, None, Wait::Held));
        until(|| lock(&fake.views.0)[&waiting].waiters == 2).await;
        {
            let slots = lock(&fake.views.0);
            assert!(slots.values().all(|slot| slot.requested == 1));
            assert_eq!(slots.values().filter(queued).count(), 4);
        }
        for _ in 0..most + 4 {
            fake.free();
        }
        for reader in readers {
            reader.await.unwrap().unwrap();
        }
        assert_eq!(fake.builds.load(SeqCst), most + 4);
    });
}

#[test]
fn builds_that_hang_in_every_turn_do_not_stop_another_view() {
    run_test(async {
        let fake = Fake::new(limits(LONG, Duration::from_secs(4)), true, 0);
        let hung: Vec<_> = (0..MAX_BUILDS)
            .map(|n| fake.ask(&format!("hung {n}"), None, Wait::Held))
            .collect();
        until(|| fake.views.0.builds.available_permits() == 0).await;
        let other = Fake::quick();
        let views = fake.views.clone();
        let source = other.source.clone();
        let reader = Reader {
            actor: "reader",
            known: None,
            after: None,
            patience: Wait::Held,
            ahead: true,
        };
        assert!(views.read("other", reader, source).await.is_ok());
        for _ in &hung {
            fake.free();
        }
        for reader in hung {
            reader.await.unwrap().unwrap();
        }
    });
}

#[test]
fn a_build_that_hangs_does_not_hide_behind_the_held_answer() {
    run_test(async {
        let fake = Fake::new(limits(Duration::ZERO, Duration::from_secs(20)), true, 0);
        fake.free();
        fake.read("k").await.unwrap();
        fake.state.store(2, SeqCst);
        assert_eq!(fake.read("k").await, Ok((1, true)));
        tokio::time::sleep(Duration::from_millis(1100)).await;
        let reader = fake.ask("k", None, Wait::Held);
        pause().await;
        assert!(!reader.is_finished(), "a hung build was hidden");
        until(|| lock(&fake.views.0)["k"].flights.len() == 2).await;
        fake.free();
        fake.free();
        assert_eq!(reader.await.unwrap().unwrap().0, 2);
    });
}

#[test]
fn readers_that_left_keep_no_more_than_the_idle_limits() {
    run_test(async {
        let size = 64 << 10;
        for (entries, bytes) in [(8, usize::MAX), (usize::MAX, 3 * size)] {
            let views = Views::with_limits(LONG, MAX_STALE, entries, bytes);
            let fake = Fake::new(views, false, size);
            for reader in 0..40 {
                fake.read(&format!("left-{reader}")).await.unwrap();
            }
            let slots = lock(&fake.views.0);
            let kept = slots.values().map(Slot::size).sum::<usize>();
            assert!(kept > size / 4 && kept <= bytes, "{kept} bytes");
            assert!(slots.len() <= entries && slots.contains_key("left-39"));
        }
    });
}

#[test]
fn an_entry_in_use_is_kept_over_the_limits() {
    run_test(async {
        let fake = Fake::new(Views::with_limits(LONG, MAX_STALE, 0, 0), true, 0);
        let reader = fake.ask("k", None, Wait::Held);
        fake.built(1).await;
        fake.free();
        fake.free();
        let other = fake.ask("other", None, Wait::Held);
        assert_eq!(reader.await.unwrap(), Ok((1, false)));
        assert_eq!(other.await.unwrap(), Ok((1, false)));
        until(|| lock(&fake.views.0).is_empty()).await;
    });
}

#[test]
fn only_a_reader_that_takes_gzip_gets_it() {
    for (accept, takes) in [
        ("gzip, deflate, br", true),
        ("br;q=1.0, GZIP;q=0.5", true),
        ("gzip;q=0", false),
        ("identity", false),
        ("*", false),
    ] {
        let headers = [("accept-encoding".parse().unwrap(), accept.parse().unwrap())];
        assert_eq!(
            respond::takes_gzip(&headers.into_iter().collect()),
            takes,
            "{accept}"
        );
    }
}
