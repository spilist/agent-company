#[path = "terminal_outcome_test.rs"]
mod outcome;
#[path = "terminal_poll_test.rs"]
mod poll;

use super::super::{
    Workspace,
    conversation::{binding, start},
};
use serde_json::{Value, json};
use std::{
    os::unix::fs::PermissionsExt,
    path::Path,
    time::{Duration, Instant},
};

fn state(w: &Workspace, etag: Option<&str>) -> (u16, Option<String>, Value) {
    let key = std::fs::read_to_string(w.credential("commander")).unwrap();
    let agent = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .build()
        .new_agent();
    let mut request = agent
        .get(format!("{}/api/state", w.endpoint))
        .header("AC-View", "board")
        .header("Authorization", format!("Bearer {}", key.trim()))
        .config()
        .timeout_global(Some(Duration::from_secs(30)))
        .build();
    if let Some(etag) = etag {
        request = request.header("If-None-Match", etag);
    }
    let mut response = request.call().unwrap();
    let status = response.status().as_u16();
    let tag = response
        .headers()
        .get("etag")
        .and_then(|value| value.to_str().ok())
        .map(str::to_owned);
    let body = response.body_mut().read_json().unwrap_or(Value::Null);
    (status, tag, body)
}

fn settled(
    w: &Workspace,
    mut tag: Option<String>,
    counted: impl Fn(&Value) -> bool,
    want: impl Fn(&Value) -> bool,
) -> (String, Value) {
    let end = Instant::now() + Duration::from_secs(30);
    let mut last: Option<Value> = None;
    loop {
        let (status, next, body) = state(w, tag.as_deref());
        match status {
            200 => {
                assert!(counted(&body), "wrong pending count: {body}");
                (tag, last) = (next, Some(body));
            }
            304 if last.as_ref().is_some_and(&want) => return (tag.unwrap(), last.unwrap()),
            304 => {}
            other => panic!("unexpected {other}: {body}"),
        }
        assert!(
            Instant::now() < end,
            "the board never settled as wanted: {last:?}"
        );
        std::thread::sleep(Duration::from_millis(100));
    }
}

fn exact(shown: impl Fn(&Value) -> bool) -> impl Fn(&Value) -> bool {
    move |body| shown(body) == (body["terminal"]["captured_later"] == 0)
}

fn pending(body: &Value) -> bool {
    body["terminal"]["captured_later"] != 0
}

fn one(body: &Value) -> bool {
    body["terminal"]["captured_later"] == 1
}

fn terminal_until(w: &Workspace, want: impl Fn(&Value) -> bool) -> Value {
    let end = Instant::now() + Duration::from_secs(30);
    loop {
        let shown = w.show()["terminal"].clone();
        if want(&shown) {
            return shown;
        }
        assert!(
            Instant::now() < end,
            "the terminal view never showed what was wanted: {shown}"
        );
        std::thread::sleep(Duration::from_millis(100));
    }
}

fn words(terminal: &Value) -> Vec<String> {
    terminal["statements"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["event"].as_str().unwrap().to_owned())
        .collect()
}

fn typed(session: &str, uuid: &str, second: u8, text: &str) -> Value {
    json!({
        "parentUuid": "00000000-0000-4000-8000-0000000000aa", "isSidechain": false,
        "promptId": "00000000-0000-4000-8000-0000000000bb", "type": "user",
        "message": {"role": "user", "content": text}, "origin": {"kind": "human"},
        "turnOrigin": "human", "uuid": uuid, "timestamp": format!("2026-12-08T00:00:{second:02}.000Z"),
        "userType": "external", "entrypoint": "cli", "cwd": "/work/project",
        "sessionId": session, "version": "2.1.337", "gitBranch": "main"
    })
}

fn log(path: &Path, rows: &[Value]) {
    std::fs::write(
        path,
        rows.iter().map(|r| format!("{r}\n")).collect::<String>(),
    )
    .unwrap();
}

fn import(w: &Workspace, path: &Path) {
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_ac"))
        .args(["conversations", "import", "claude"])
        .arg(&w.store)
        .arg(path)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

fn hook(state: &Path, rows: &[(&str, &Path, i64)]) {
    let dir = state.join("agent-company");
    std::fs::create_dir_all(&dir).unwrap();
    let db = rusqlite::Connection::open(dir.join("codex-inputs.sqlite3")).unwrap();
    db.execute_batch("CREATE TABLE IF NOT EXISTS input_event(id INTEGER PRIMARY KEY,session TEXT,turn TEXT,text TEXT,provider TEXT,checkout TEXT,source TEXT,at INTEGER);").unwrap();
    for (session, source, at) in rows {
        db.execute(
            "INSERT INTO input_event(session,turn,text,provider,source,at) VALUES (?1,'t','typed','claude',?2,?3)",
            rusqlite::params![session, source.to_str().unwrap(), at],
        )
        .unwrap();
    }
}

fn at(second: u8) -> i64 {
    1796688000 + i64::from(second)
}

#[test]
fn new_words_reach_recent_without_a_hand_import_and_each_main_keeps_its_own_boundary() {
    let mut w = Workspace::new();
    let state = w.directory.path().join("state");
    std::fs::write(
        w.directory.path().join("state-home"),
        state.to_str().unwrap(),
    )
    .unwrap();
    w.stop();
    w.start();
    start(&w);
    w.apply("bind-b", "worker-b", binding(1, "worker-b"));
    let (a, b) = (
        w.directory.path().join("a.jsonl"),
        w.directory.path().join("b.jsonl"),
    );

    log(&a, &[typed("fixture-worker-a", "a-1", 1, "First to A.")]);
    import(&w, &a);
    log(
        &a,
        &[
            typed("fixture-worker-a", "a-1", 1, "First to A."),
            typed("fixture-worker-a", "a-2", 5, "Second to A, never imported."),
        ],
    );
    log(&b, &[typed("fixture-worker-b", "b-1", 30, "Late to B.")]);
    import(&w, &b);
    hook(
        &state,
        &[
            ("fixture-worker-a", &a, at(5)),
            ("fixture-worker-b", &b, at(30)),
        ],
    );

    let shown = terminal_until(&w, |t| words(t) == ["a-1", "a-2", "b-1"]);
    let events: Vec<_> = shown["statements"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["event"].as_str().unwrap())
        .collect();
    assert_eq!(events, ["a-1", "a-2", "b-1"], "{shown}");
    let reach = |session: &str| {
        shown["sessions"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["session"] == session)
            .unwrap()
            .clone()
    };
    assert_eq!(reach("fixture-worker-a")["captured_later"], 0, "{shown}");
    assert_eq!(
        reach("fixture-worker-a")["read_through"],
        "2026-12-08T00:00:05.000Z"
    );
    assert_eq!(reach("fixture-worker-b")["captured_later"], 0);
    assert_eq!(shown["captured_later"], 0);

    std::fs::remove_file(&a).unwrap();
    hook(&state, &[("fixture-worker-a", &a, at(40))]);
    let shown = w.show()["terminal"].clone();
    assert_eq!(
        reach_of(&shown, "fixture-worker-a")["captured_later"],
        1,
        "{shown}"
    );
    assert_eq!(
        reach_of(&shown, "fixture-worker-b")["captured_later"],
        0,
        "{shown}"
    );
    assert_eq!(
        shown["captured_later"], 1,
        "B's import at 30 does not hide A's input at 40"
    );

    hook(
        &state,
        &[("fixture-worker-b", Path::new("/nonexistent"), at(50))],
    );
    let shown = w.show()["terminal"].clone();
    assert_eq!(
        reach_of(&shown, "fixture-worker-b")["captured_later"],
        1,
        "{shown}"
    );
}

#[test]
fn two_word_same_second_are_both_shown_without_a_hand_import() {
    let mut w = Workspace::new();
    let state_home = w.directory.path().join("state");
    std::fs::write(
        w.directory.path().join("state-home"),
        state_home.to_str().unwrap(),
    )
    .unwrap();
    w.stop();
    w.start();
    start(&w);
    let a = w.directory.path().join("a.jsonl");
    log(
        &a,
        &[typed("fixture-worker-a", "a-1", 5, "First in the second.")],
    );
    import(&w, &a);
    log(
        &a,
        &[
            typed("fixture-worker-a", "a-1", 5, "First in the second."),
            typed("fixture-worker-a", "a-2", 5, "Second in the same second."),
        ],
    );
    hook(&state_home, &[("fixture-worker-a", &a, at(5))]);
    let shown = terminal_until(&w, |t| words(t) == ["a-1", "a-2"]);
    let events: Vec<_> = shown["statements"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["event"].as_str().unwrap())
        .collect();
    assert_eq!(events, ["a-1", "a-2"], "{shown}");
    assert_eq!(shown["captured_later"], 0, "{shown}");
}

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
        assert!(
            exact(|b: &Value| events(&b["terminal"]) == ["a-1", "a-2"])(&body),
            "wrong pending count: {body}"
        );
    }
    let mut signal = [0; 128];
    let len = admission
        .recv(&mut signal)
        .expect("first post-expiry poll did not admit the retry");
    assert_eq!(&signal[..len], b"fixture-worker-a");
    let (_, retried) = settled(
        &w,
        Some(etag),
        exact(|body: &Value| events(&body["terminal"]) == ["a-1", "a-2"]),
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
    let (etag, first) = settled(&w, None, exact(shown), shown);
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
        assert!(
            exact(|b: &Value| events(b) == ["a-1", "a-2", "a-3"])(&body),
            "wrong pending count: {body}"
        );
    }
    let mut signal = [0; 128];
    let len = admission
        .recv(&mut signal)
        .expect("first post-expiry poll did not admit the retry");
    assert_eq!(&signal[..len], b"fixture-worker-a");
    let shown = |body: &Value| events(body) == ["a-1", "a-2", "a-3"];
    let (_, retried) = settled(&w, Some(mid), exact(shown), shown);
    assert_eq!(retried["terminal"]["captured_later"], 0, "{retried}");
    drop(journal);
}

#[test]
fn marked_tail_rows_do_not_count_as_pending_terminal_input() {
    let mut w = Workspace::new();
    let state_home = w.directory.path().join("state");
    std::fs::write(
        w.directory.path().join("state-home"),
        state_home.to_str().unwrap(),
    )
    .unwrap();
    w.stop();
    w.start();
    start(&w);
    let a = w.directory.path().join("a.jsonl");
    log(&a, &[typed("fixture-worker-a", "a-1", 1, "First to A.")]);
    import(&w, &a);
    let meta = json!({
        "parentUuid": "00000000-0000-4000-8000-0000000000aa", "isSidechain": false,
        "promptId": "00000000-0000-4000-8000-0000000000bb", "type": "user",
        "message": {"role": "user", "content": "Headless SDK row."}, "origin": {"kind": "human"},
        "promptSource": "sdk", "turnOrigin": "human", "uuid": "m-1",
        "timestamp": "2026-12-08T00:00:05.000Z", "userType": "external",
        "entrypoint": "cli", "cwd": "/work/project", "sessionId": "fixture-worker-a",
        "version": "2.1.337", "gitBranch": "main"
    });
    log(
        &a,
        &[typed("fixture-worker-a", "a-1", 1, "First to A."), meta],
    );
    hook(&state_home, &[("fixture-worker-a", &a, at(5))]);
    let snapshots = || -> i64 {
        rusqlite::Connection::open(w.store.join("conversations.sqlite3"))
            .unwrap()
            .query_row("SELECT count(*) FROM snapshots", [], |r| r.get(0))
            .unwrap()
    };
    let before = snapshots();
    let shown = w.show()["terminal"].clone();
    assert_eq!(shown["captured_later"], 0, "{shown}");
    assert_eq!(snapshots(), before, "{shown}");
}

fn reach_of(shown: &Value, session: &str) -> Value {
    shown["sessions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["session"] == session)
        .unwrap()
        .clone()
}
