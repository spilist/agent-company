use super::*;
use serde_json::json;
use std::sync::{
    atomic::{AtomicUsize, Ordering::SeqCst},
    mpsc,
};
use std::time::Duration;

impl<T> Turns<T> {
    fn owners(&self, key: &str) -> usize {
        self.0
            .lock()
            .unwrap()
            .get(key)
            .map_or(0, Weak::strong_count)
    }
}

impl Share {
    fn admitting(members: usize) -> Self {
        Self::with_members(members, Views::default())
    }
}

fn answer(tag: &str) -> Result<Answer, Failure> {
    let ready = Ready::new(tag.into(), &json!({"tag": tag}));
    Ok(Arc::new(ready.unwrap()))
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
        let share = Arc::new(Share::admitting(4));
        let builds = Arc::new(AtomicUsize::new(0));
        let read = |arrived| {
            let (share, builds) = (share.clone(), builds.clone());
            tokio::spawn(async move {
                let build = move || {
                    let build = builds.fetch_add(1, SeqCst) + 1;
                    std::thread::sleep(Duration::from_millis(30));
                    answer(&build.to_string())
                };
                share
                    .read("k", false, arrived, build)
                    .await
                    .unwrap()
                    .tag
                    .clone()
            })
        };
        let arrived = Instant::now();
        let readers = [arrived; 4].map(read);
        for reader in readers {
            assert_eq!(reader.await.unwrap(), "1");
        }
        assert_eq!(read(Instant::now()).await.unwrap(), "2");
        assert_eq!(
            share.answers.owners("k"),
            0,
            "an answer outlived its readers"
        );
    });
}

#[test]
fn a_reader_that_arrives_during_a_build_never_gets_what_that_build_saw_earlier() {
    run(async {
        let share = Arc::new(Share::admitting(4));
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
        let share = Arc::new(Share::admitting(1));
        let (first, go) = hold(&share, "running", false).await;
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
        let lead = share.read("board", true, Instant::now(), || answer("board"));
        assert_eq!(lead.await.unwrap().tag, "board");
        go.send(()).unwrap();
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
        let share = Arc::new(Share::admitting(1));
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
        let share = Arc::new(Share::admitting(1));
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
                    .clone()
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
        while share.answers.owners("queued") > 0 {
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
fn different_tasks_that_wait_together_share_one_common_part_and_a_later_one_does_not() {
    let root = tempfile::tempdir().unwrap();
    crate::workspace::store::initialize(root.path()).unwrap();
    run(async {
        let share = Arc::new(Share::admitting(1));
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
                let read = share.read_over(&share.tasks, (task, false, arrived), open, build);
                read.await.unwrap().tag.clone()
            })
        };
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
        assert_eq!(share.tasks.owners("members"), 0);
    });
}

#[test]
fn a_shared_transaction_ends_with_its_build_when_the_only_reader_has_hung_up() {
    let root = tempfile::tempdir().unwrap();
    crate::workspace::store::initialize(root.path()).unwrap();
    run(async {
        let share = Arc::new(Share::admitting(1));
        let (go, wait) = mpsc::channel::<()>();
        let (began, begun) = tokio::sync::oneshot::channel();
        let reader = tokio::spawn({
            let (share, root) = (share.clone(), root.path().to_owned());
            async move {
                let open = move || {
                    began.send(()).unwrap();
                    wait.recv().unwrap();
                    Ok(TaskReads::open(&root, None).unwrap())
                };
                let build = |_: &TaskReads| answer("t");
                let asked = ("t", false, Instant::now());
                share.read_over(&share.tasks, asked, open, build).await
            }
        });
        begun.await.unwrap();
        reader.abort();
        assert!(reader.await.unwrap_err().is_cancelled());
        assert_eq!(share.tasks.owners("members"), 1, "the build still runs");
        go.send(()).unwrap();
        while share.tasks.owners("members") > 0 {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        let db = rusqlite::Connection::open(root.path().join("journal.sqlite3")).unwrap();
        db.busy_timeout(Duration::ZERO).unwrap();
        db.execute_batch("PRAGMA journal_mode=WAL; CREATE TABLE after_read(x INTEGER) STRICT;")
            .unwrap();
        let held = || -> i64 {
            db.execute("INSERT INTO after_read VALUES (1)", []).unwrap();
            db.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |r| r.get(0))
                .unwrap()
        };
        assert_eq!(held(), 0, "a read transaction still holds the log");
        let open = TaskReads::open(root.path(), None).unwrap();
        assert_eq!(held(), 1, "this check would not notice an open transaction");
        drop(open);
        assert_eq!(held(), 0);
    });
}

#[test]
fn members_leave_turns_to_the_page_and_the_leads_and_everyone_waits_for_the_same_ones() {
    run(async {
        let views = Views::default();
        let share = Arc::new(Share::with_members(views::MAX_BUILDS / 2, views.clone()));
        let members = [
            hold(&share, "one", false).await,
            hold(&share, "two", false).await,
        ];
        let lead = hold(&share, "lead", true).await;
        let page = views.turn("board").await;
        let (asked, began) = (share.clone(), Arc::new(AtomicUsize::new(0)));
        let counted = began.clone();
        let late = tokio::spawn(async move {
            let build = move || {
                counted.fetch_add(1, SeqCst);
                answer("late")
            };
            asked.read("late", true, Instant::now(), build).await
        });
        while share.answers.owners("late") == 0 {
            tokio::task::yield_now().await;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert_eq!(began.load(SeqCst), 0);
        drop(views.turn("first").await);
        drop(page);
        late.await.unwrap().unwrap();
        for (read, go) in members.into_iter().chain([lead]) {
            go.send(()).unwrap();
            read.await.unwrap().unwrap();
        }
    });
}

#[test]
fn a_loop_reads_the_store_again_only_after_a_change() {
    let dir = tempfile::tempdir().unwrap();
    store::initialize(dir.path()).unwrap();
    let app = Arc::new(super::super::compare_tests::app(dir.path()));
    let readings = Loops {
        rows: Some("readings".into()),
        ..Default::default()
    };
    let read = || {
        let headers = axum::http::HeaderMap::new();
        let actor = Actor("commander".into());
        run(workers(app.clone(), actor, readings.clone(), &headers)).unwrap();
        let loops = app.share.loops.lock().unwrap();
        assert_eq!(loops.len(), 1);
        loops.values().next().unwrap().2.clone()
    };
    let first = read();
    assert!(Arc::ptr_eq(&first, &read()), "nothing changed");
    let db = crate::storage::database(&dir.path().join("journal.sqlite3")).unwrap();
    db.pragma_update(None, "foreign_keys", false).unwrap();
    db.execute(
        "INSERT INTO workspace_readings(source,subject,level,summary,since,observed_at,valid_seconds)
         VALUES('main','Worker w exit blocked','attention','Look','2026-01-01T00:00:00Z','2026-01-01T00:00:00Z',60)",
        [],
    )
    .unwrap();
    let told = |answer: &Ready| {
        let packed = flate2::read::GzDecoder::new(&answer.gzip[..]);
        std::io::read_to_string(packed).unwrap()
    };
    let second = read();
    assert!(told(&second).contains("Worker w exit blocked"));
    assert!(!told(&first).contains("Worker w exit blocked"));
    assert!(Arc::ptr_eq(&second, &read()));
}
