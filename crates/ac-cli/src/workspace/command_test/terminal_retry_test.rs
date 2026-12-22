use super::*;

#[test]
fn a_failed_import_retries_an_unchanged_log_after_the_interval() {
    let mut w = Workspace::new();
    let state_home = w.directory.path().join("state");
    std::fs::write(
        w.directory.path().join("state-home"),
        state_home.to_str().unwrap(),
    )
    .unwrap();
    w.stop();
    std::fs::write(w.directory.path().join("terminal-admission-enabled"), "").unwrap();
    w.start();
    start(&w);
    let a = w.directory.path().join("a.jsonl");
    log(&a, &[typed("fixture-worker-a", "a-1", 1, "First to A.")]);
    import(&w, &a);
    log(
        &a,
        &[
            typed("fixture-worker-a", "a-1", 1, "First to A."),
            typed("fixture-worker-a", "a-2", 5, "Second to A, never imported."),
        ],
    );
    hook(&state_home, &[("fixture-worker-a", &a, at(5))]);
    let stamp = std::fs::metadata(&a).unwrap();
    let events = |shown: &Value| -> Vec<String> {
        shown["statements"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| s["event"].as_str().unwrap().to_owned())
            .collect()
    };

    let journal = w.hold_revision();
    let archive = w.store.join("conversations.sqlite3");
    let mode = std::fs::metadata(&archive).unwrap().permissions().mode();
    std::fs::set_permissions(&archive, std::fs::Permissions::from_mode(mode & !0o222)).unwrap();
    let admission =
        std::os::unix::net::UnixDatagram::bind(w.directory.path().join("terminal-admission.sock"))
            .unwrap();
    admission.set_nonblocking(true).unwrap();
    let started = Instant::now();
    let (status, first, failed) = state(&w, None);
    let mut signal = [0; 128];
    let len = admission
        .recv(&mut signal)
        .expect("initial admission signal");
    assert_eq!(&signal[..len], b"fixture-worker-a");
    let failed = failed["terminal"].clone();
    assert_eq!(status, 200, "{failed}");
    let etag = first.unwrap();
    assert_eq!(events(&failed), ["a-1"], "{failed}");
    assert_eq!(failed["captured_later"], 1, "{failed}");
    let (status, repeated, _) = state(&w, None);
    assert_eq!(status, 200, "{failed}");
    assert_eq!(repeated.as_deref(), Some(etag.as_str()));
    let log = w.directory.path().join("server.stderr");
    let end = Instant::now() + Duration::from_secs(30);
    while !std::fs::read_to_string(&log)
        .unwrap_or_default()
        .contains("ac terminal import failed session=\"fixture-worker-a\"")
    {
        assert!(
            Instant::now() < end,
            "the read-only archive import never failed"
        );
        std::thread::sleep(Duration::from_millis(50));
    }

    std::fs::set_permissions(&archive, std::fs::Permissions::from_mode(mode)).unwrap();
    let immediate = w.show()["terminal"].clone();
    assert_eq!(events(&immediate), ["a-1"], "{immediate}");
    assert_eq!(immediate["captured_later"], 1, "{immediate}");
    assert_eq!(state(&w, Some(&etag)).0, 304);
    let unchanged = std::fs::metadata(&a).unwrap();
    assert_eq!(unchanged.len(), stamp.len());
    assert_eq!(unchanged.modified().unwrap(), stamp.modified().unwrap());

    assert_eq!(
        admission.recv(&mut signal).unwrap_err().kind(),
        std::io::ErrorKind::WouldBlock,
        "unexpected earlier retry admission"
    );
    std::thread::sleep(Duration::from_secs(11));
    eprintln!("elapsed before retry poll: {:?}", started.elapsed());
    let (status, _, body) = state(&w, Some(&etag));
    assert!(
        status == 200 || status == 304,
        "unexpected {status}: {body}"
    );
    if status == 200 {
        let terminal = &body["terminal"];
        assert!(
            behind(terminal, &["a-1"]) || current(terminal, &["a-1", "a-2"]),
            "unexpected board on the way: {body}"
        );
    }
    let mut signal = [0; 128];
    let len = admission
        .recv(&mut signal)
        .expect("first post-expiry poll did not admit the retry");
    assert_eq!(&signal[..len], b"fixture-worker-a");
    let (_, retried) = poll_until(
        &w,
        Some(etag),
        false,
        |body| behind(&body["terminal"], &["a-1"]) || current(&body["terminal"], &["a-1", "a-2"]),
        |body| events(&body["terminal"]) == ["a-1", "a-2"],
    );
    let retried = retried["terminal"].clone();
    assert_eq!(retried["captured_later"], 0, "{retried}");
    assert_eq!(
        reach_of(&retried, "fixture-worker-a")["captured_later"],
        0,
        "{retried}"
    );
    drop(journal);
}

#[test]
fn a_statement_within_the_retry_interval_reaches_a_conditional_poll_after_expiry() {
    let mut w = Workspace::new();
    let state_home = w.directory.path().join("state");
    std::fs::write(
        w.directory.path().join("state-home"),
        state_home.to_str().unwrap(),
    )
    .unwrap();
    w.stop();
    std::fs::write(w.directory.path().join("terminal-admission-enabled"), "").unwrap();
    w.start();
    start(&w);
    let a = w.directory.path().join("a.jsonl");
    log(
        &a,
        &[
            typed("fixture-worker-a", "a-1", 1, "First to A."),
            typed("fixture-worker-a", "a-2", 5, "Second to A."),
        ],
    );
    hook(&state_home, &[("fixture-worker-a", &a, at(5))]);
    let events = |shown: &Value| -> Vec<String> {
        shown["terminal"]["statements"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| s["event"].as_str().unwrap().to_owned())
            .collect()
    };
    let journal = w.hold_revision();
    let shown = |body: &Value| events(body) == ["a-1", "a-2"];
    let admission =
        std::os::unix::net::UnixDatagram::bind(w.directory.path().join("terminal-admission.sock"))
            .unwrap();
    admission.set_nonblocking(true).unwrap();
    let started = Instant::now();
    let (etag, first) = settled(
        &w,
        None,
        |body| behind(&body["terminal"], &[]) || current(&body["terminal"], &["a-1", "a-2"]),
        shown,
    );
    let mut signal = [0; 128];
    let len = admission
        .recv(&mut signal)
        .expect("initial admission signal");
    assert_eq!(&signal[..len], b"fixture-worker-a");
    assert_eq!(first["terminal"]["captured_later"], 0, "{first}");

    log(
        &a,
        &[
            typed("fixture-worker-a", "a-1", 1, "First to A."),
            typed("fixture-worker-a", "a-2", 5, "Second to A."),
            typed("fixture-worker-a", "a-3", 6, "Third to A."),
        ],
    );
    hook(&state_home, &[("fixture-worker-a", &a, at(6))]);
    let (status, mid, stale) = state(&w, Some(&etag));
    assert_eq!(status, 200, "{stale}");
    let mid = mid.unwrap();
    assert_eq!(events(&stale), ["a-1", "a-2"], "{stale}");
    assert_eq!(stale["terminal"]["captured_later"], 1, "{stale}");
    assert_eq!(state(&w, Some(&mid)).0, 304);

    assert_eq!(
        admission.recv(&mut signal).unwrap_err().kind(),
        std::io::ErrorKind::WouldBlock,
        "unexpected earlier retry admission"
    );
    std::thread::sleep(Duration::from_secs(11));
    eprintln!("elapsed before retry poll: {:?}", started.elapsed());
    let (status, _, body) = state(&w, Some(&mid));
    assert!(
        status == 200 || status == 304,
        "unexpected {status}: {body}"
    );
    if status == 200 {
        let terminal = &body["terminal"];
        assert!(
            behind(terminal, &["a-1", "a-2"]) || current(terminal, &["a-1", "a-2", "a-3"]),
            "unexpected board on the way: {body}"
        );
    }
    let mut signal = [0; 128];
    let len = admission
        .recv(&mut signal)
        .expect("first post-expiry poll did not admit the retry");
    assert_eq!(&signal[..len], b"fixture-worker-a");
    let shown = |body: &Value| events(body) == ["a-1", "a-2", "a-3"];
    let (_, retried) = poll_until(
        &w,
        Some(mid),
        false,
        |body| {
            behind(&body["terminal"], &["a-1", "a-2"])
                || current(&body["terminal"], &["a-1", "a-2", "a-3"])
        },
        shown,
    );
    assert_eq!(retried["terminal"]["captured_later"], 0, "{retried}");
    drop(journal);
}
