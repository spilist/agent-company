use super::*;
use std::sync::{
    atomic::{AtomicI64, AtomicUsize, Ordering::SeqCst},
    mpsc,
};

const LONG: Duration = Duration::from_secs(60);

struct Fake {
    views: Arc<Views>,
    state: Arc<AtomicI64>,
    builds: Arc<AtomicUsize>,
    source: Arc<Source>,
    release: mpsc::Sender<()>,
}

type Answer = Result<(i64, bool), Failure>;

impl Fake {
    fn new(views: Views, held: bool, size: usize) -> Self {
        let (release, gate) = mpsc::channel::<()>();
        let gate = Mutex::new(gate);
        let (state, builds) = (Arc::new(AtomicI64::new(1)), Arc::new(AtomicUsize::new(0)));
        let (seen, store, count) = (state.clone(), state.clone(), builds.clone());
        let source = Arc::new(Source {
            revision: Box::new(move || Some(seen.load(SeqCst).abs())),
            build: Box::new(move |known| {
                let state = store.load(SeqCst);
                let tag = format!("\"{state}\"");
                if known == Some(&tag) {
                    return Ok(None);
                }
                count.fetch_add(1, SeqCst);
                if held {
                    gate.lock().unwrap().recv().unwrap();
                }
                if state < 0 {
                    return Err((StatusCode::SERVICE_UNAVAILABLE, json!({"error": "busy"})));
                }
                let pad: String = (0..size / 64)
                    .map(|part| crate::storage::digest(&part.to_le_bytes()))
                    .collect();
                Ok(Some(
                    Ready::new(tag, &json!({"state": state, "pad": pad, "threads": [{"id": format!("thread-{state}")}]})).unwrap(),
                ))
            }),
        });
        Self {
            views: Arc::new(views),
            state,
            builds,
            source,
            release,
        }
    }

    fn quick() -> Self {
        Self::new(limits(LONG, MAX_STALE), false, 0)
    }

    fn held(wait: Duration) -> Self {
        Self::new(limits(wait, MAX_STALE), true, 0)
    }

    fn ask(
        &self,
        key: &str,
        known: Option<&str>,
        patience: Wait,
    ) -> tokio::task::JoinHandle<Answer> {
        let (views, source) = (self.views.clone(), self.source.clone());
        let (key, known) = (key.to_owned(), known.map(str::to_owned));
        tokio::spawn(async move {
            let reader = Reader {
                actor: key.strip_prefix("board ").unwrap_or("reader"),
                known: known.as_deref(),
                after: (key == "board").then_some("first"),
                patience,
            };
            let (ready, stale) = views.read(&key, reader, source).await?;
            let value: Value = serde_json::from_slice(&ready.raw().unwrap()).unwrap();
            Ok((value["state"].as_i64().unwrap(), stale))
        })
    }

    async fn read(&self, key: &str) -> Answer {
        self.ask(key, None, Wait::Held).await.unwrap()
    }

    async fn built(&self, count: usize) {
        until(|| self.builds.load(SeqCst) == count).await;
    }

    async fn finished(&self, ticket: u64) {
        until(|| lock(&self.views.0)["k"].finished >= ticket).await;
    }

    fn free(&self) {
        self.release.send(()).unwrap();
    }
}

fn limits(wait: Duration, expiry: Duration) -> Views {
    Views::with_limits(wait, expiry, MAX_IDLE_ENTRIES, MAX_IDLE_BYTES)
}

async fn until(mut done: impl FnMut() -> bool) {
    for _ in 0..5000 {
        if done() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(2)).await;
    }
    panic!("the condition did not hold within ten seconds");
}

async fn pause() {
    tokio::time::sleep(Duration::from_millis(50)).await;
}

fn run_test(test: impl Future<Output = ()>) {
    let mut runtime = tokio::runtime::Builder::new_multi_thread();
    runtime.enable_time().build().unwrap().block_on(test);
}

#[test]
fn an_unchanged_store_is_built_once_however_often_it_is_read() {
    run_test(async {
        let fake = Fake::quick();
        for _ in 0..20 {
            assert_eq!(fake.read("k").await, Ok((1, false)));
        }
        fake.views.wrote("reader");
        assert_eq!(fake.read("k").await, Ok((1, false)));
        assert_eq!(fake.builds.load(SeqCst), 1);
        fake.state.store(2, SeqCst);
        assert_eq!(fake.read("k").await, Ok((2, false)));
        assert_eq!(fake.builds.load(SeqCst), 2);
    });
}

#[test]
fn cold_readers_share_one_build_that_goes_on_when_they_leave() {
    run_test(async {
        let fake = Fake::held(Duration::ZERO);
        let readers: Vec<_> = (0..4).map(|_| fake.ask("k", None, Wait::Held)).collect();
        fake.built(1).await;
        until(|| lock(&fake.views.0)["k"].waiters == 4).await;
        for reader in readers {
            reader.abort();
            assert!(reader.await.unwrap_err().is_cancelled());
        }
        assert_eq!(lock(&fake.views.0)["k"].waiters, 0);
        fake.free();
        assert_eq!(fake.read("k").await.unwrap().0, 1);
        assert_eq!(fake.builds.load(SeqCst), 1);
    });
}

#[test]
fn a_reader_that_has_the_held_answer_gets_the_change_from_its_next_read() {
    run_test(async {
        let fake = Fake::held(Duration::from_millis(30));
        fake.free();
        assert_eq!(fake.read("k").await, Ok((1, false)));
        fake.state.store(2, SeqCst);
        let slow = fake.ask("k", Some("\"1\""), Wait::Held);
        fake.built(2).await;
        tokio::time::sleep(Duration::from_millis(2500)).await;
        assert!(!slow.is_finished(), "a build of 2.5 seconds was missed");
        assert_eq!(fake.read("k").await, Ok((1, true)));
        fake.state.store(3, SeqCst);
        let later = fake.ask("k", Some("\"0\""), Wait::Held);
        fake.built(3).await;
        fake.free();
        assert_eq!(slow.await.unwrap(), Ok((2, false)));
        pause().await;
        assert!(!later.is_finished(), "the read lacks a change before it");
        fake.free();
        assert_eq!(later.await.unwrap(), Ok((3, false)));
    });
}

#[test]
fn a_change_is_built_before_an_open_page_asks_and_for_nobody_else() {
    run_test(async {
        let fake = Fake::quick();
        fake.read("k").await.unwrap();
        fake.state.store(2, SeqCst);
        fake.views.follow();
        pause().await;
        assert_eq!(fake.builds.load(SeqCst), 1);
        let known = fake.ask("k", Some("\"1\""), Wait::Held);
        assert_eq!(known.await.unwrap(), Ok((2, false)));
        fake.state.store(3, SeqCst);
        fake.views.follow();
        fake.built(3).await;
        until(|| lock(&fake.views.0)["k"].idle()).await;
        assert_eq!(fake.read("k").await, Ok((3, false)));
        assert_eq!(fake.builds.load(SeqCst), 3);
    });
}

#[test]
fn a_reader_that_has_the_held_answer_waits_no_longer_than_its_limit() {
    run_test(async {
        let mut views = limits(Duration::ZERO, MAX_STALE);
        assert!(views.0.drawn > Duration::from_secs(5) && views.0.drawn < Duration::from_secs(10));
        Arc::get_mut(&mut views.0).unwrap().drawn = Duration::from_millis(40);
        let fake = Fake::new(views, true, 0);
        fake.free();
        fake.read("k").await.unwrap();
        fake.state.store(2, SeqCst);
        let known = fake.ask("k", Some("\"1\""), Wait::Held);
        assert_eq!(known.await.unwrap(), Ok((1, true)));
        fake.built(2).await;
        fake.free();
    });
}

#[test]
fn a_look_waits_for_a_check_that_began_after_it() {
    run_test(async {
        let fake = Fake::held(Duration::ZERO);
        fake.free();
        fake.read("k").await.unwrap();
        fake.state.store(2, SeqCst);
        assert_eq!(fake.read("k").await, Ok((1, true)));
        fake.built(2).await;
        let look = fake.ask("k", None, Wait::Fresh);
        until(|| lock(&fake.views.0)["k"].requested == 3).await;
        fake.state.store(3, SeqCst);
        fake.free();
        fake.built(3).await;
        assert!(!look.is_finished(), "the look took a build older than it");
        fake.free();
        assert_eq!(look.await.unwrap(), Ok((3, false)));
    });
}

#[test]
fn a_writer_never_gets_an_older_answer_and_waits_for_one_build() {
    run_test(async {
        let fake = Fake::held(Duration::ZERO);
        fake.free();
        fake.read("k").await.unwrap();
        fake.state.store(2, SeqCst);
        assert_eq!(fake.read("k").await, Ok((1, true)));
        fake.built(2).await;

        fake.state.store(3, SeqCst);
        fake.views.wrote("someone else");
        assert_eq!(fake.read("k").await, Ok((1, true)));
        fake.views.wrote("reader");
        let writer = fake.ask("k", Some("\"1\""), Wait::Held);
        fake.built(3).await;
        let again = fake.ask("k", None, Wait::Held);
        pause().await;
        assert_eq!(fake.builds.load(SeqCst), 3);
        assert!(!writer.is_finished() && !again.is_finished());
        fake.free();
        fake.free();
        assert_eq!(writer.await.unwrap(), Ok((3, false)));
        assert_eq!(again.await.unwrap(), Ok((3, false)));
        until(|| lock(&fake.views.0)["k"].flights.is_empty()).await;
        assert_eq!(fake.read("k").await.unwrap().0, 3);
    });
}

#[test]
fn an_older_build_that_ends_last_does_not_replace_the_newer() {
    run_test(async {
        let (hold, gate) = mpsc::channel::<()>();
        let (gate, state) = (Mutex::new(gate), Arc::new(AtomicI64::new(1)));
        let store = state.clone();
        let begun = Arc::new(AtomicUsize::new(0));
        let started = begun.clone();
        let source = Arc::new(Source {
            revision: Box::new(|| None),
            build: Box::new(move |_| {
                let state = store.load(SeqCst);
                if state == 1 {
                    started.store(1, SeqCst);
                    gate.lock().unwrap().recv().unwrap();
                }
                Ok(Some(
                    Ready::new(format!("\"{state}\""), &json!({})).unwrap(),
                ))
            }),
        });
        let views = Arc::new(limits(Duration::ZERO, MAX_STALE));
        let reader = || Reader {
            actor: "reader",
            known: None,
            after: None,
            patience: Wait::Held,
        };
        let (older, build) = (views.clone(), source.clone());
        let older = tokio::spawn(async move { older.read("k", reader(), build).await });
        until(|| begun.load(SeqCst) == 1).await;
        state.store(2, SeqCst);
        views.wrote("reader");
        let newer = views.read("k", reader(), source.clone()).await.unwrap();
        assert_eq!(newer.0.tag, "\"2\"");
        assert_eq!(older.await.unwrap().unwrap().0.tag, "\"2\"");
        hold.send(()).unwrap();
        until(|| lock(&views.0)["k"].flights.is_empty()).await;
        assert_eq!(
            lock(&views.0)["k"].held.as_ref().unwrap().answer.tag,
            "\"2\""
        );
    });
}

#[test]
fn a_failed_build_is_told_until_one_succeeds() {
    run_test(async {
        let fake = Fake::held(Duration::ZERO);
        fake.free();
        fake.read("k").await.unwrap();
        fake.state.store(-2, SeqCst);
        assert_eq!(fake.read("k").await, Ok((1, true)));
        fake.free();
        fake.finished(2).await;
        let (one, two) = (
            fake.ask("k", None, Wait::Held),
            fake.ask("k", None, Wait::Held),
        );
        fake.built(3).await;
        pause().await;
        assert!(!one.is_finished() && !two.is_finished());
        fake.free();
        fake.free();
        for reader in [one, two] {
            let (status, _) = reader.await.unwrap().unwrap_err();
            assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
        }
        fake.state.store(3, SeqCst);
        fake.free();
        assert_eq!(fake.read("k").await, Ok((3, false)));
    });
}

#[test]
fn an_answer_nobody_confirmed_for_too_long_is_not_shown() {
    run_test(async {
        let fake = Fake::new(limits(Duration::ZERO, Duration::from_millis(40)), true, 0);
        fake.free();
        fake.read("k").await.unwrap();
        fake.state.store(2, SeqCst);
        pause().await;
        let expired = fake.ask("k", None, Wait::Held);
        fake.built(2).await;
        pause().await;
        assert!(!expired.is_finished(), "an expired answer was shown");
        fake.free();
        assert_eq!(expired.await.unwrap(), Ok((2, false)));
    });
}

#[test]
fn a_board_that_lacks_what_the_first_view_names_is_not_shown() {
    run_test(async {
        let fake = Fake::held(Duration::ZERO);
        fake.free();
        fake.read("board").await.unwrap();
        fake.state.store(2, SeqCst);
        fake.free();
        assert_eq!(fake.read("first").await, Ok((2, false)));
        let board = fake.ask("board", None, Wait::Held);
        fake.built(3).await;
        pause().await;
        assert!(!board.is_finished(), "the tapped conversation is missing");
        fake.free();
        assert_eq!(board.await.unwrap(), Ok((2, false)));
    });
}

#[test]
fn an_address_opens_for_any_reader_with_an_answer_that_can_name_it() {
    run_test(async {
        let fake = Fake::held(Duration::ZERO);
        let address = "/ac/main/thread-2".parse().unwrap();
        fake.free();
        fake.read("board worker").await.unwrap();
        let first = fake.ask("board commander", None, Wait::Fresh);
        fake.built(2).await;
        fake.state.store(2, SeqCst);
        fake.views.opened(&address);
        for (reader, builds) in [("board commander", 3), ("board worker", 4)] {
            let page = fake.ask(reader, None, Wait::Held);
            fake.built(builds).await;
            tokio::time::sleep(Duration::from_millis(2500)).await;
            assert!(!page.is_finished(), "{reader} got an answer without it");
            fake.free();
            fake.free();
            assert_eq!(page.await.unwrap(), Ok((2, false)));
        }
        first.await.unwrap().unwrap();
    });
}

#[test]
fn an_unknown_address_opened_again_and_again_builds_nothing() {
    run_test(async {
        let fake = Fake::quick();
        fake.read("board worker").await.unwrap();
        for _ in 0..20 {
            fake.views.opened(&"/ac/main/none".parse().unwrap());
        }
        pause().await;
        assert!(lock(&fake.views.0)["board worker"].idle());
        for _ in 0..3 {
            fake.views.opened(&"/ac/main/none".parse().unwrap());
            assert_eq!(fake.read("board worker").await, Ok((1, false)));
        }
        assert_eq!(fake.builds.load(SeqCst), 1);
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
