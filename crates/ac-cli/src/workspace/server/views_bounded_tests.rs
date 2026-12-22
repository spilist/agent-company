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
        let fake = Fake::new(views(Duration::ZERO, Duration::from_secs(60)), true, 0);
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
fn a_bounded_read_with_a_tag_waits_for_the_build_that_covers_it() {
    run_test(async {
        let fake = Fake::new(views(Duration::ZERO, Duration::from_millis(20)), true, 0);
        fake.free();
        fake.ask("board s", None, Wait::Held)
            .await
            .unwrap()
            .unwrap();
        fake.state.store(2, SeqCst);
        let tagged = fake.ask("board s", Some("\"1\""), Wait::Bounded);
        pause().await;
        assert!(!tagged.is_finished(), "an older scoped board was shown");
        fake.free();
        assert_eq!(tagged.await.unwrap(), Ok((2, false)));
    });
}

#[test]
fn a_bounded_page_load_does_not_get_a_scoped_board_from_before_the_page_opened() {
    run_test(async {
        let fake = Fake::new(views(Duration::ZERO, Duration::from_millis(20)), true, 0);
        fake.free();
        fake.ask("board s", None, Wait::Held)
            .await
            .unwrap()
            .unwrap();
        fake.views.opened();
        fake.state.store(2, SeqCst);
        let refused = fake.ask("board s", None, Wait::Bounded).await.unwrap();
        let (status, body) = refused.unwrap_err();
        assert!(building(status, &body), "{status} {body}");
        fake.free();
        let read = fake.ask("board s", None, Wait::Held).await.unwrap();
        assert_eq!(read.unwrap().0, 2);
    });
}
