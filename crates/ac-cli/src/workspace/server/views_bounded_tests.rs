use super::tests::{Fake, pause, run_test};
use super::*;
use std::sync::atomic::Ordering::SeqCst;

fn views(wait: Duration, cold: Duration) -> Views {
    let limits = Views::with_limits(wait, MAX_STALE, MAX_IDLE_ENTRIES, MAX_IDLE_BYTES);
    let mut inner = Arc::into_inner(limits.0).unwrap();
    inner.cold = cold;
    Views(Arc::new(inner))
}

#[test]
fn a_bounded_cold_read_answers_building_then_the_same_build_serves_the_next_read() {
    run_test(async {
        let fake = Fake::new(views(Duration::ZERO, Duration::from_millis(50)), true, 0);
        let refused = fake.ask("cold", None, Wait::Bounded).await.unwrap();
        let (status, body) = refused.unwrap_err();
        assert!(building(status, &body), "{status} {body}");
        let waiting = fake.ask("cold", None, Wait::Held);
        pause().await;
        fake.free();
        assert_eq!(waiting.await.unwrap(), Ok((1, false)));
        let next = fake.ask("cold", None, Wait::Bounded).await.unwrap();
        assert_eq!(next.unwrap().0, 1);
        assert_eq!(fake.builds.load(SeqCst), 1);
        fake.state.store(2, SeqCst);
        let held = fake.ask("cold", None, Wait::Bounded).await.unwrap();
        assert_eq!(held, Ok((1, true)));
        fake.free();
        fake.state.store(-3, SeqCst);
        fake.free();
        let failed = fake.ask("failing", None, Wait::Bounded).await.unwrap();
        assert!(!building(
            StatusCode::SERVICE_UNAVAILABLE,
            &failed.unwrap_err().1
        ));
    });
}

#[test]
fn a_held_board_that_lacks_the_conversation_asked_for_is_not_shown() {
    run_test(async {
        let fake = Fake::new(views(Duration::ZERO, Duration::from_secs(20)), true, 0);
        fake.free();
        fake.ask("k", None, Wait::Held).await.unwrap().unwrap();
        fake.state.store(2, SeqCst);
        let earlier = Instant::now().checked_sub(2 * CONFIRMED).unwrap();
        lock(&fake.views.0)
            .get_mut("k")
            .unwrap()
            .held
            .as_mut()
            .unwrap()
            .at = earlier;
        let read = |needs: &'static str| {
            let (views, source) = (fake.views.clone(), fake.source.clone());
            tokio::spawn(async move {
                let reader = Reader {
                    actor: "reader",
                    known: None,
                    after: None,
                    needs: Some(needs),
                    patience: Wait::Bounded,
                };
                let (ready, stale) = views.read("k", reader, source).await.unwrap();
                (ready.tag.clone(), stale)
            })
        };
        assert_eq!(read("thread-1").await.unwrap(), ("\"1\"".into(), true));
        let new = read("thread-2");
        pause().await;
        assert!(
            !new.is_finished(),
            "a board without the conversation was shown"
        );
        fake.free();
        assert_eq!(new.await.unwrap(), ("\"2\"".into(), false));
    });
}
