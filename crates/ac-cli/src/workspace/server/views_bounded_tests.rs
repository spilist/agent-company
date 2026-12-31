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
        assert!(building(&(status, Json(body))));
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
        let (status, body) = failed.unwrap_err();
        assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
        assert!(!building(&(status, Json(body))));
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
        assert!(building(&(status, Json(body))));
        fake.free();
        let read = fake.ask("board s", None, Wait::Held).await.unwrap();
        assert_eq!(read.unwrap().0, 2);
    });
}

const WATCHDOG: Duration = Duration::from_secs(5);

fn single_worker_runtime() -> (tokio::runtime::Runtime, std::thread::ThreadId) {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .enable_all()
        .build()
        .unwrap();
    let (tx, rx) = std::sync::mpsc::channel();
    runtime.spawn(async move {
        let _ = tx.send(std::thread::current().id());
    });
    let worker = rx
        .recv_timeout(WATCHDOG)
        .expect("single-worker runtime did not start");
    assert_ne!(worker, std::thread::current().id());
    (runtime, worker)
}

fn assert_worker_progresses(
    runtime: &tokio::runtime::Runtime,
    worker: std::thread::ThreadId,
    context: &str,
) {
    let (done_tx, done_rx) = std::sync::mpsc::channel();
    runtime.spawn(async move {
        tokio::task::yield_now().await;
        let _ = done_tx.send(std::thread::current().id());
    });
    let ran_on = done_rx
        .recv_timeout(WATCHDOG)
        .unwrap_or_else(|_| panic!("Tokio worker stayed blocked during {context}"));
    assert_eq!(ran_on, worker);
}

struct TestWorkspace {
    _dir: tempfile::TempDir,
    app: Arc<crate::workspace::server::app::App>,
    token: String,
}

impl TestWorkspace {
    fn new(origin: &str) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        crate::workspace::store::initialize(root).unwrap();
        crate::workspace::credentials::key(root, None).unwrap();
        crate::workspace::credentials::key(root, Some("administration")).unwrap();
        let db = crate::storage::database(&root.join("journal.sqlite3")).unwrap();
        crate::workspace::threads::authority::register(
            &db,
            "worker-a",
            "codex",
            "prov-a",
            "worker-a",
            "2026-01-01T00:00:00Z",
        )
        .unwrap();
        let token = crate::workspace::credentials::key(root, Some("worker-a")).unwrap();
        drop(db);
        let mut app = crate::workspace::server::compare_tests::app(root);
        app.origin = origin.into();
        Self {
            _dir: dir,
            app: Arc::new(app),
            token,
        }
    }
}

struct BlockingGate {
    entered_tx: Mutex<Option<std::sync::mpsc::Sender<std::thread::ThreadId>>>,
    release_rx: Mutex<Option<std::sync::mpsc::Receiver<()>>>,
}

impl BlockingGate {
    fn new() -> (
        Arc<Self>,
        std::sync::mpsc::Receiver<std::thread::ThreadId>,
        std::sync::mpsc::Sender<()>,
    ) {
        let (entered_tx, entered_rx) = std::sync::mpsc::channel();
        let (release_tx, release_rx) = std::sync::mpsc::channel();
        let gate = Arc::new(Self {
            entered_tx: Mutex::new(Some(entered_tx)),
            release_rx: Mutex::new(Some(release_rx)),
        });
        (gate, entered_rx, release_tx)
    }

    fn enter(&self) {
        if let Some(tx) = self.entered_tx.lock().unwrap().take() {
            let _ = tx.send(std::thread::current().id());
        }
    }

    fn wait(&self) {
        if let Some(rx) = self.release_rx.lock().unwrap().take() {
            let _ = rx.recv();
        }
    }

    fn enter_and_wait(&self) {
        self.enter();
        self.wait();
    }
}

#[test]
fn revision_runs_off_tokio_workers_and_never_holds_slots_lock() {
    let (runtime, worker) = single_worker_runtime();
    let views = Arc::new(views(Duration::ZERO, Duration::from_secs(60)));
    let slots_free = Arc::new(std::sync::atomic::AtomicBool::new(true));
    let (gate, entered_rx, release_tx) = BlockingGate::new();

    let v_rev = views.clone();
    let free_rev = slots_free.clone();
    let source = Arc::new(Source {
        revision: Box::new(move || {
            if v_rev.0.slots.try_lock().is_err() {
                free_rev.store(false, SeqCst);
            }
            gate.enter_and_wait();
            Some(1)
        }),
        build: Box::new(|_, _| {
            Ok(Some(
                Ready::new("\"1\"".into(), &json!({"state": 1})).unwrap(),
            ))
        }),
    });

    let (done_tx, done_rx) = std::sync::mpsc::channel();
    let v_read = views.clone();
    let s_read = source.clone();
    runtime.spawn(async move {
        let reader = Reader {
            actor: "worker",
            known: None,
            after: None,
            patience: Wait::Held,
            ahead: true,
        };
        let _ = done_tx.send(v_read.read("k", reader, s_read).await);
    });

    let rev_thread = entered_rx
        .recv_timeout(WATCHDOG)
        .expect("Views::read did not enter revision()");

    let (probe_tx, probe_rx) = std::sync::mpsc::channel();
    let v_probe = views.clone();
    runtime.spawn(async move {
        let unlocked = v_probe.0.slots.try_lock().is_ok();
        tokio::task::yield_now().await;
        let _ = probe_tx.send((std::thread::current().id(), unlocked));
    });
    let (ran_on, unlocked) = probe_rx
        .recv_timeout(WATCHDOG)
        .expect("Tokio worker stayed blocked during Views::read revision()");
    assert_eq!(ran_on, worker);
    assert!(
        unlocked,
        "inner.slots was held while (source.revision)() was blocked"
    );
    assert_ne!(rev_thread, worker);
    assert!(done_rx.try_recv().is_err());

    release_tx.send(()).unwrap();
    let (ready, stale) = done_rx
        .recv_timeout(WATCHDOG)
        .expect("Views::read did not finish after release")
        .unwrap();
    assert_eq!(ready.tag, "\"1\"");
    assert!(!stale);
    assert!(
        slots_free.load(SeqCst),
        "inner.slots was held during (source.revision)()"
    );
}

#[test]
fn state_follow_does_not_block_tokio_worker() {
    let ws = TestWorkspace::new("");
    let (runtime, worker) = single_worker_runtime();

    let (followed_tx, followed_rx) = std::sync::mpsc::channel();
    let followed_tx = Mutex::new(Some(followed_tx));
    let builds = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let builds_src = builds.clone();
    let page_source = Arc::new(Source {
        revision: Box::new(|| Some(0)),
        build: Box::new(move |_, _| {
            let n = builds_src.fetch_add(1, SeqCst);
            if n > 0
                && let Some(tx) = followed_tx.lock().unwrap().take()
            {
                let _ = tx.send(());
            }
            Ok(Some(
                Ready::new(format!("\"{}\"", n + 1), &json!({"state": n + 1})).unwrap(),
            ))
        }),
    });
    runtime.block_on(async {
        let reader = Reader {
            actor: "worker-a",
            known: Some("\"0\""),
            after: None,
            patience: Wait::Held,
            ahead: true,
        };
        ws.app.views.read("k", reader, page_source).await.unwrap();
    });

    let (locked_tx, locked_rx) = std::sync::mpsc::channel();
    let (gate, entered_rx, release_tx) = BlockingGate::new();
    let hold_app = ws.app.clone();
    let hold_gate = gate.clone();
    let holder = std::thread::spawn(move || {
        let _guard = hold_app.monitor.lock().unwrap();
        let _ = locked_tx.send(());
        hold_gate.wait();
    });
    locked_rx
        .recv_timeout(WATCHDOG)
        .expect("monitor holder did not acquire App.monitor");

    let _hook = crate::workspace::server::app::test_hooks::install(&ws.app.root, move |point| {
        if point == "revision" {
            gate.enter();
        }
    });

    let follow = runtime.spawn(crate::workspace::server::state::follow(ws.app.clone()));
    let rev_thread = entered_rx
        .recv_timeout(WATCHDOG)
        .expect("state::follow did not enter App::revision()");

    assert_worker_progresses(&runtime, worker, "state::follow monitor lock");
    assert_ne!(rev_thread, worker);
    assert!(
        followed_rx.try_recv().is_err(),
        "state::follow finished revision() while App.monitor was held"
    );

    release_tx.send(()).unwrap();
    holder.join().unwrap();
    followed_rx
        .recv_timeout(WATCHDOG)
        .expect("state::follow did not trigger view follow after App.monitor release");
    follow.abort();
    let _ = runtime.block_on(follow);
}

#[test]
fn authenticate_does_not_block_tokio_worker() {
    let ws = TestWorkspace::new("http://127.0.0.1");
    let (runtime, worker) = single_worker_runtime();

    let (addr_tx, addr_rx) = std::sync::mpsc::channel();
    let (done_tx, done_rx) = tokio::sync::oneshot::channel::<()>();
    let app_srv = ws.app.clone();
    let srv = runtime.spawn(async move {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        addr_tx.send(listener.local_addr().unwrap()).unwrap();
        let router = axum::Router::new()
            .route("/ping", axum::routing::get(|| async { StatusCode::OK }))
            .layer(axum::middleware::from_fn_with_state(
                app_srv.clone(),
                crate::workspace::server::authenticate,
            ))
            .with_state(app_srv);
        axum::serve(listener, router)
            .with_graceful_shutdown(async move {
                let _ = done_rx.await;
            })
            .await
            .unwrap();
    });
    let url = format!("http://{}/ping", addr_rx.recv_timeout(WATCHDOG).unwrap());

    let agent = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .build()
        .new_agent();
    assert_eq!(agent.get(&url).call().unwrap().status(), 401);
    assert_eq!(
        agent
            .get(&url)
            .header("Authorization", "Bearer invalid")
            .call()
            .unwrap()
            .status(),
        401
    );
    let wrong_origin = agent
        .get(&url)
        .header("Authorization", &format!("Bearer {}", ws.token))
        .header("Origin", "https://evil.example")
        .call()
        .unwrap();
    assert_eq!(wrong_origin.status(), 403);
    assert!(
        wrong_origin
            .into_body()
            .read_to_string()
            .unwrap()
            .contains("browser origin")
    );

    let (gate, entered_rx, release_tx) = BlockingGate::new();
    let _hook = crate::workspace::server::app::test_hooks::install(&ws.app.root, move |point| {
        if point == "authenticate" {
            gate.enter_and_wait();
        }
    });

    let (resp_tx, resp_rx) = std::sync::mpsc::channel::<u16>();
    let url_req = url.clone();
    let auth_hdr = format!("Bearer {}", ws.token);
    let client = std::thread::spawn(move || {
        let agent = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .build()
            .new_agent();
        let status = agent
            .get(&url_req)
            .header("Authorization", &auth_hdr)
            .header("Origin", "http://127.0.0.1")
            .call()
            .unwrap()
            .status()
            .as_u16();
        let _ = resp_tx.send(status);
    });

    let auth_thread = entered_rx
        .recv_timeout(WATCHDOG)
        .expect("authenticate did not enter blocking work");

    assert_worker_progresses(&runtime, worker, "authenticate blocking I/O");
    assert_ne!(auth_thread, worker);
    assert!(
        resp_rx.try_recv().is_err(),
        "authenticate responded before blocking work was released"
    );

    release_tx.send(()).unwrap();
    let status = resp_rx
        .recv_timeout(WATCHDOG)
        .expect("authenticate client did not finish after release");
    client.join().unwrap();
    assert_eq!(status, 200);

    let _ = done_tx.send(());
    runtime.block_on(srv).unwrap();
}
