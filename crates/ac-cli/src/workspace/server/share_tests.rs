use super::*;
use std::sync::{
    atomic::{AtomicUsize, Ordering::SeqCst},
    mpsc,
};
use std::time::Duration;

fn answer(tag: &str) -> Result<Answer, Failure> {
    Ok(encode(tag.into(), &json!({"tag": tag}), true).unwrap())
}

fn run<T>(test: impl Future<Output = T>) -> T {
    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .unwrap()
        .block_on(async { tokio::time::timeout(Duration::from_secs(20), test).await })
        .expect("a reader waited for ever")
}

/// Starts a read whose build blocks until the returned sender speaks.
async fn hold(
    share: &Arc<Share>,
    key: &'static str,
    lead: bool,
) -> (
    tokio::task::JoinHandle<Result<Answer, Failure>>,
    mpsc::Sender<()>,
) {
    let (go, wait) = mpsc::channel();
    let (began, begun) = tokio::sync::oneshot::channel();
    let share = share.clone();
    let read = tokio::spawn(async move {
        let build = move || {
            began.send(()).unwrap();
            wait.recv().unwrap();
            answer("first")
        };
        share.read(key, lead, Instant::now(), build).await
    });
    begun.await.unwrap();
    (read, go)
}

#[test]
fn readers_that_arrive_together_share_one_build_and_a_later_reader_gets_its_own() {
    run(async {
        let share = Arc::new(Share::with_turns(4, 1));
        let builds = Arc::new(AtomicUsize::new(0));
        let read = |arrived| {
            let (share, builds) = (share.clone(), builds.clone());
            tokio::spawn(async move {
                let build = move || {
                    let build = builds.fetch_add(1, SeqCst) + 1;
                    std::thread::sleep(Duration::from_millis(30));
                    answer(&build.to_string())
                };
                share.read("k", false, arrived, build).await.unwrap().tag
            })
        };
        let arrived = Instant::now();
        let readers = [arrived; 4].map(read);
        for reader in readers {
            assert_eq!(reader.await.unwrap(), "1");
        }
        assert_eq!(read(Instant::now()).await.unwrap(), "2");
        assert!(
            share.answers.all().is_empty(),
            "an answer outlived its readers"
        );
    });
}

#[test]
fn a_reader_that_arrives_during_a_build_never_gets_what_that_build_saw_earlier() {
    run(async {
        let share = Arc::new(Share::with_turns(4, 1));
        let (first, go) = hold(&share, "k", false).await;
        let late = tokio::spawn({
            let share = share.clone();
            async move {
                let asked = Instant::now();
                share.read("k", false, asked, || answer("second")).await
            }
        });
        tokio::time::sleep(Duration::from_millis(30)).await;
        go.send(()).unwrap();
        assert_eq!(first.await.unwrap().unwrap().tag, "first");
        assert_eq!(late.await.unwrap().unwrap().tag, "second");
    });
}

#[test]
fn an_abandoned_reader_builds_nothing_and_a_running_build_keeps_its_permit() {
    run(async {
        let share = Arc::new(Share::with_turns(1, 1));
        let (first, go) = hold(&share, "running", false).await;
        // Its reader leaves while the build runs: the only permit is still in use.
        first.abort();
        assert!(first.await.unwrap_err().is_cancelled());
        assert_eq!(share.members.available_permits(), 0);
        let built = Arc::new(AtomicUsize::new(0));
        let waiting = ["x", "y", "z"].map(|key| {
            let (share, built) = (share.clone(), built.clone());
            tokio::spawn(async move {
                let build = move || {
                    built.fetch_add(1, SeqCst);
                    answer("never")
                };
                share.read(key, false, Instant::now(), build).await
            })
        });
        tokio::time::sleep(Duration::from_millis(30)).await;
        for reader in &waiting {
            reader.abort();
        }
        // The commander is answered while every member turn is taken.
        let lead = share.read("board", true, Instant::now(), || answer("board"));
        assert_eq!(lead.await.unwrap().tag, "board");
        go.send(()).unwrap();
        // The next member gets the freed permit, and a retry never gets the older answer.
        let next = share.read("next", false, Instant::now(), || answer("next"));
        assert_eq!(next.await.unwrap().tag, "next");
        let retry = share.read("running", false, Instant::now(), || answer("rebuilt"));
        assert_eq!(retry.await.unwrap().tag, "rebuilt");
        assert_eq!(built.load(SeqCst), 0);
    });
}

#[test]
fn a_failure_reaches_its_own_readers_and_not_the_next_one() {
    run(async {
        let share = Arc::new(Share::with_turns(1, 1));
        let fail = || Err((StatusCode::CONFLICT, json!({"error": "no such task"})));
        let failed = share.read("k", false, Instant::now(), fail).await;
        assert_eq!(failed.err().unwrap().0, StatusCode::CONFLICT);
        let next = share.read("k", false, Instant::now(), || answer("t"));
        assert_eq!(next.await.unwrap().tag, "t");
        let panics = share.read("p", false, Instant::now(), || panic!("a broken build"));
        assert_eq!(
            panics.await.err().unwrap().0,
            StatusCode::INTERNAL_SERVER_ERROR
        );
        let next = share.read("p", false, Instant::now(), || answer("t"));
        assert_eq!(next.await.unwrap().tag, "t");
    });
}

#[test]
fn a_client_that_hangs_up_in_the_queue_never_starts_its_build() {
    use std::io::Write;
    run(async {
        let share = Arc::new(Share::with_turns(1, 1));
        let (running, go) = hold(&share, "running", false).await;
        let (arrived, built) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
        let route = {
            let (share, arrived, built) = (share.clone(), arrived.clone(), built.clone());
            move || async move {
                arrived.fetch_add(1, SeqCst);
                let build = move || {
                    built.fetch_add(1, SeqCst);
                    answer("late")
                };
                share
                    .read("queued", false, Instant::now(), build)
                    .await
                    .unwrap()
                    .tag
            }
        };
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let app = axum::Router::new().route("/", axum::routing::get(route));
        tokio::spawn(async { axum::serve(listener, app).await });
        let mut client = std::net::TcpStream::connect(address).unwrap();
        client
            .write_all(b"GET / HTTP/1.1\r\nhost: x\r\n\r\n")
            .unwrap();
        while arrived.load(SeqCst) == 0 {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        drop(client);
        // The queued request owned the only other handle on its turn.
        while share
            .answers
            .all()
            .get("queued")
            .is_some_and(|turn| Arc::strong_count(turn) > 1)
        {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        go.send(()).unwrap();
        running.await.unwrap().unwrap();
        let next = share.read("next", false, Instant::now(), || answer("next"));
        assert_eq!(next.await.unwrap().tag, "next");
        assert_eq!(built.load(SeqCst), 0);
    });
}

#[test]
fn a_reader_without_gzip_gets_the_same_json() {
    let headers = |value: &'static str| {
        let mut headers = axum::http::HeaderMap::new();
        headers.insert("accept-encoding", value.parse().unwrap());
        headers
    };
    assert!(accepts_gzip(&headers("br, GZIP;q=0.5")));
    assert!(!accepts_gzip(&headers("gzip;q=0, zstd")));
    run(async {
        let plain = respond(answer("t").unwrap(), &headers("zstd"));
        assert!(!plain.headers().contains_key("content-encoding"));
        let body = axum::body::to_bytes(plain.into_body(), 1000).await.unwrap();
        assert_eq!(&body[..], br#"{"tag":"t"}"#);
        let packed = respond(answer("t").unwrap(), &headers("gzip"));
        assert_eq!(packed.headers()["content-encoding"], "gzip");
    });
}

#[test]
fn different_tasks_that_wait_together_share_one_common_part_and_a_later_one_does_not() {
    let root = tempfile::tempdir().unwrap();
    crate::workspace::store::initialize(root.path()).unwrap();
    run(async {
        let share = Arc::new(Share::with_turns(1, 1));
        let opened = Arc::new(AtomicUsize::new(0));
        let read = |task: &'static str, arrived| {
            let (share, opened) = (share.clone(), opened.clone());
            let root = root.path().to_owned();
            tokio::spawn(async move {
                let open = move || {
                    opened.fetch_add(1, SeqCst);
                    Ok(TaskReads::open(&root, None).unwrap())
                };
                let build = move |_: &TaskReads| answer(task);
                let read = share.read_task(task, false, arrived, open, build);
                read.await.unwrap().tag
            })
        };
        // Both arrive while the only permit is taken, so neither can begin early.
        let (running, go) = hold(&share, "running", false).await;
        let arrived = Instant::now();
        let together = [read("one", arrived), read("two", arrived)];
        tokio::time::sleep(Duration::from_millis(30)).await;
        assert_eq!(opened.load(SeqCst), 0);
        go.send(()).unwrap();
        running.await.unwrap().unwrap();
        let [one, two] = together;
        assert_eq!(one.await.unwrap(), "one");
        assert_eq!(two.await.unwrap(), "two");
        assert_eq!(opened.load(SeqCst), 1);
        assert_eq!(read("three", Instant::now()).await.unwrap(), "three");
        assert_eq!(opened.load(SeqCst), 2);
        assert!(
            share.tasks.all().is_empty(),
            "a transaction outlived its readers"
        );
    });
}
