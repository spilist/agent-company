use super::*;
use axum::{
    body::{Body, to_bytes},
    http::{HeaderMap, HeaderValue, Request as HttpRequest},
};
use serde_json::{Value, json};

#[test]
fn generated_file_decisions_and_lifecycle_match_the_lean_evaluator() {
    let requests = [
        Request::Metadata,
        Request::Content(ExpectedVersion::Absent),
        Request::Content(ExpectedVersion::Invalid),
        Request::Content(ExpectedVersion::Different),
        Request::Content(ExpectedVersion::Matching),
    ];
    let mut cases = vec![];
    let mut actual = vec![];
    for bits in 0..32 {
        for facts in 0..8 {
            let b = |i| bits & (1 << i) != 0;
            let f = |i| facts & (1 << i) != 0;
            let a = Access {
                authenticated: b(0),
                exposed_root: b(1),
                allowed_path: b(2),
                confined_handle: b(3),
                supported_entry: b(4),
            };
            let o = generated::observe(f(0), f(1), f(2));
            for (index, r) in requests.iter().enumerate() {
                cases.push(json!({"kind":"read","bits":bits,"reachable":f(0),"present":f(1),"stable":f(2),"request":index}));
                actual.push(json!({"observation":o,"permitted":generated::permitted(a,o,*r),"bytes":generated::bytes_readable(a,o,*r)}));
            }
        }
    }
    for (si, state) in [
        generated::ViewState::Absent,
        generated::ViewState::Reserved,
        generated::ViewState::Active,
    ]
    .iter()
    .enumerate()
    {
        for (ai, action) in [
            generated::ViewAction::Activate,
            generated::ViewAction::Renew,
            generated::ViewAction::Close,
        ]
        .iter()
        .enumerate()
        {
            cases.push(json!({"kind":"view","state":si,"action":ai}));
            actual.push(json!({"next":generated::view_step(*state,*action),"authorizes":generated::view_authorizes(*state)}));
        }
    }
    assert_eq!(
        actual,
        crate::test_lean::evaluate_operation::<_, Vec<Value>>("journal", "files-eval", &cases)
    );
}

struct Fixture {
    dir: tempfile::TempDir,
    files: State,
    credential: String,
}
impl Fixture {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("source")).unwrap();
        std::fs::write(dir.path().join("report.md"), "Original report").unwrap();
        std::fs::write(dir.path().join("private.jsonl"), "PRIVATE").unwrap();
        let config = dir.path().join("files.json");
        std::fs::write(
            &config,
            json!({"host":"fixture", "roots":[
                {"id":"source","label":"Source","path":dir.path().join("source")},
                {"id":"report","label":"Original report","path":dir.path().join("report.md")}
            ]})
            .to_string(),
        )
        .unwrap();
        let store = dir.path().join("store");
        let credential = super::super::credentials::key(&store, None).unwrap();
        let files = State::load(&store, "http://localhost", Some(&config)).unwrap();
        Self {
            dir,
            files,
            credential,
        }
    }
    fn reference(path: &str) -> FileRef {
        FileRef {
            root: "source".into(),
            path: path.into(),
        }
    }
}

#[test]
#[cfg(target_os = "linux")]
fn confined_handles_feed_native_head_range_and_stream_without_following_moved_directories() {
    let f = Fixture::new();
    let root = f.dir.path().join("source");
    std::fs::create_dir(root.join("a")).unwrap();
    std::fs::write(root.join("a/file.txt"), b"ORIGINAL-CONTENT").unwrap();
    let reference = Fixture::reference("a/file.txt");
    let first = f.files.open(&reference).unwrap();
    let intermediate = native::open(&f.files.roots[0].anchor, "a").unwrap();
    std::fs::rename(root.join("a"), f.dir.path().join("moved")).unwrap();
    std::fs::write(f.dir.path().join("moved/file.txt"), "OUTSIDE-SENTINEL").unwrap();
    assert!(
        f.files
            .content(&reference, Some(&first.entry.version))
            .is_err()
    );
    drop(intermediate);
    std::fs::create_dir(root.join("a")).unwrap();
    std::fs::write(root.join("a/file.txt"), b"ORIGINAL-CONTENT").unwrap();
    let observed = f.files.open(&reference).unwrap().entry;
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(async {
        for (method, range, status, expected) in [
            ("HEAD", None, 200, b"".as_slice()),
            ("GET", Some("bytes=0-7"), 206, b"ORIGINAL".as_slice()),
            ("GET", None, 200, b"ORIGINAL-CONTENT".as_slice()),
        ] {
            let opened = f
                .files
                .content(&reference, Some(&observed.version))
                .unwrap();
            let mut request = HttpRequest::builder().method(method);
            if let Some(range) = range {
                request = request.header("range", range);
            }
            let response = stream::respond(
                opened.file,
                &opened.entry,
                false,
                request.body(Body::empty()).unwrap(),
            )
            .await
            .unwrap();
            assert_eq!(response.status().as_u16(), status);
            assert_eq!(
                response.headers()["content-type"],
                "text/plain; charset=utf-8"
            );
            if status == 206 {
                assert_eq!(response.headers()["content-range"], "bytes 0-7/16");
            }
            assert_eq!(
                to_bytes(response.into_body(), 1024).await.unwrap().as_ref(),
                expected
            );
        }
        let cancelled = f
            .files
            .content(&reference, Some(&observed.version))
            .unwrap();
        let alias = native::alias(&cancelled.file);
        let target = std::fs::read_link(&alias).unwrap();
        let pending = stream::respond(
            cancelled.file,
            &cancelled.entry,
            false,
            HttpRequest::new(Body::empty()),
        )
        .await
        .unwrap();
        assert_eq!(std::fs::read_link(&alias).unwrap(), target);
        drop(pending);
        assert_ne!(std::fs::read_link(&alias).ok(), Some(target));
        let opened = f
            .files
            .content(&reference, Some(&observed.version))
            .unwrap();
        std::fs::rename(root.join("a/file.txt"), root.join("previous.txt")).unwrap();
        std::fs::write(root.join("a/file.txt"), "REPLACEMENT").unwrap();
        let response = stream::respond(
            opened.file,
            &opened.entry,
            false,
            HttpRequest::new(Body::empty()),
        )
        .await
        .unwrap();
        assert_eq!(
            to_bytes(response.into_body(), 1024).await.unwrap().as_ref(),
            b"ORIGINAL-CONTENT"
        );
    });
    assert_eq!(
        f.files
            .content(&reference, Some(&observed.version))
            .err()
            .unwrap()
            .code,
        "changed"
    );
    for version in [None, Some("bad")] {
        assert_eq!(
            f.files.content(&reference, version).err().unwrap().code,
            "version_required"
        );
    }
    assert!(
        f.files
            .resolve(f.dir.path().join("report.md").to_str().unwrap())
            .is_ok()
    );
    assert!(
        f.files
            .resolve(f.dir.path().join("private.jsonl").to_str().unwrap())
            .is_err()
    );
    assert!(
        f.files
            .open(&FileRef {
                root: "report".into(),
                path: "../private.jsonl".into()
            })
            .is_err()
    );
    rustix::fs::mkfifoat(rustix::fs::CWD, root.join("pipe"), rustix::fs::Mode::RUSR).unwrap();
    assert_eq!(
        f.files
            .open(&Fixture::reference("pipe"))
            .unwrap()
            .entry
            .kind,
        Kind::Unsupported
    );
}

#[test]
#[cfg(target_os = "linux")]
fn listing_caps_skipped_work_and_invalidates_a_cursor_moved_out_of_its_root() {
    let f = Fixture::new();
    let root = f.dir.path().join("source");
    std::fs::create_dir(root.join("hidden")).unwrap();
    for index in 0..10000 {
        std::fs::write(root.join(format!("hidden/.skip-{index}")), "").unwrap();
    }
    let hidden = Fixture::reference("hidden");
    let memory = || {
        std::fs::read_to_string("/proc/self/status")
            .unwrap()
            .lines()
            .find(|line| line.starts_with("VmRSS:"))
            .unwrap()
            .to_owned()
    };
    let before = memory();
    let started = std::time::Instant::now();
    let page = f.files.list("commander", &hidden, None).unwrap();
    eprintln!(
        "10,000 hidden-entry fixture: first page {:?}; RSS before {before}, after {}; scanned {}, shown {}, skipped {}",
        started.elapsed(),
        memory(),
        page.scanned,
        page.entries.len(),
        page.skipped
    );
    assert_eq!(
        (page.scanned, page.skipped, page.entries.len()),
        (1000, 1000, 0)
    );
    std::fs::rename(root.join("hidden"), f.dir.path().join("outside")).unwrap();
    std::fs::write(f.dir.path().join("outside/OUTSIDE-SENTINEL"), "private").unwrap();
    assert!(
        f.files
            .list("commander", &hidden, page.next.as_deref())
            .is_err()
    );
}

#[test]
fn real_read_session_records_refuse_late_activation_renewal_and_cookies_after_close() {
    let f = Fixture::new();
    let mut s = f.files.sessions.lock().unwrap();
    let time = now();
    let reserve = |s: &mut sessions::Sessions| {
        s.apply(
            &f.files.epoch,
            "commander",
            &f.credential,
            sessions::Command::Reserve,
            time,
        )
        .unwrap()
        .0
        .id
    };
    let id = reserve(&mut s);
    assert!(s.owned(&id, "commander", &f.credential, time).is_err());
    s.apply(
        &f.files.epoch,
        "commander",
        &f.credential,
        sessions::Command::Close { id: id.clone() },
        time,
    )
    .unwrap();
    assert!(
        s.apply(
            &f.files.epoch,
            "commander",
            &f.credential,
            sessions::Command::Activate { id },
            time
        )
        .is_err()
    );
    let id = reserve(&mut s);
    let (_, cookie) = s
        .apply(
            &f.files.epoch,
            "commander",
            &f.credential,
            sessions::Command::Activate { id: id.clone() },
            time,
        )
        .unwrap();
    let mut headers = HeaderMap::new();
    headers.insert(
        "cookie",
        HeaderValue::from_str(cookie.as_ref().unwrap().split(';').next().unwrap()).unwrap(),
    );
    assert_eq!(
        s.authenticate(&id, &headers, &f.files.store, time).unwrap(),
        "commander"
    );
    s.apply(
        &f.files.epoch,
        "commander",
        &f.credential,
        sessions::Command::Renew { id: id.clone() },
        time + 1,
    )
    .unwrap();
    s.apply(
        &f.files.epoch,
        "commander",
        &f.credential,
        sessions::Command::Close { id: id.clone() },
        time + 2,
    )
    .unwrap();
    assert!(
        s.authenticate(&id, &headers, &f.files.store, time + 3)
            .is_err()
    );
    assert!(
        s.apply(
            &f.files.epoch,
            "commander",
            &f.credential,
            sessions::Command::Renew { id: id.clone() },
            time + 3
        )
        .is_err()
    );
    assert!(
        s.apply(
            &f.files.epoch,
            "commander",
            &f.credential,
            sessions::Command::Activate { id },
            time + 3
        )
        .is_err()
    );
    let expiring = reserve(&mut s);
    s.apply(
        &f.files.epoch,
        "commander",
        &f.credential,
        sessions::Command::Activate {
            id: expiring.clone(),
        },
        time,
    )
    .unwrap();
    assert!(
        s.owned(&expiring, "commander", &f.credential, time + 900_001)
            .is_err()
    );
    assert!(
        s.apply(
            &f.files.epoch,
            "commander",
            &f.credential,
            sessions::Command::Renew { id: expiring },
            time + 900_002
        )
        .is_err()
    );
}
