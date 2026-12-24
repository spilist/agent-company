#[path = "terminal_outcome_test.rs"]
mod outcome;
#[path = "terminal_poll_test.rs"]
mod poll;
#[path = "terminal_retry_test.rs"]
mod retry;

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
    tag: Option<String>,
    counted: impl Fn(&Value) -> bool,
    want: impl Fn(&Value) -> bool,
) -> (String, Value) {
    let written = tag.is_some();
    poll_until(w, tag, written, counted, want)
}

fn poll_until(
    w: &Workspace,
    mut tag: Option<String>,
    written: bool,
    counted: impl Fn(&Value) -> bool,
    want: impl Fn(&Value) -> bool,
) -> (String, Value) {
    let end = Instant::now() + Duration::from_secs(30);
    let mut last: Option<Value> = None;
    loop {
        let (status, next, body) = state(w, tag.as_deref());
        match status {
            200 => {
                let went_back = last.as_ref().is_some_and(&want) && !want(&body);
                assert!(
                    counted(&body) && !went_back,
                    "unexpected board on the way: {body}"
                );
                (tag, last) = (next, Some(body));
            }
            304 if last.as_ref().is_some_and(&want) => return (tag.unwrap(), last.unwrap()),
            304 => assert!(
                !written || last.is_some(),
                "the write did not change the board tag"
            ),
            other => panic!("unexpected {other}: {body}"),
        }
        assert!(
            Instant::now() < end,
            "the board never settled as wanted: {last:?}"
        );
        std::thread::sleep(Duration::from_millis(100));
    }
}

fn behind(terminal: &Value, rows: &[&str]) -> bool {
    words(terminal) == rows && terminal["captured_later"] != 0
}

fn current(terminal: &Value, rows: &[&str]) -> bool {
    words(terminal) == rows && terminal["captured_later"] == 0
}

fn one(body: &Value) -> bool {
    body["terminal"]["captured_later"] == 1
}

fn terminal_until(w: &Workspace, before: &[&str], after: &[&str]) -> Value {
    let end = Instant::now() + Duration::from_secs(30);
    loop {
        let shown = w.show()["terminal"].clone();
        if current(&shown, after) {
            return shown;
        }
        assert!(
            behind(&shown, before),
            "unexpected terminal view on the way: {shown}"
        );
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

fn recent(w: &Workspace) -> Value {
    recent_of(w)["terminal"].take()
}

fn recent_of(w: &Workspace) -> Value {
    let mut response = ureq::get(format!("{}/api/state", w.endpoint))
        .header("AC-View", "first")
        .header("Authorization", w.authorization("commander"))
        .call()
        .unwrap();
    response.body_mut().read_json::<Value>().unwrap()["recent"].take()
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

    let shown = terminal_until(&w, &["a-1", "b-1"], &["a-1", "a-2", "b-1"]);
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

    assert_eq!(recent(&w)["complete"], true);
    std::fs::remove_file(&a).unwrap();
    hook(&state, &[("fixture-worker-a", &a, at(40))]);
    assert_eq!(recent(&w)["complete"], false);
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
fn recent_keeps_the_newest_words_over_an_older_main_and_never_calls_an_unread_archive_empty() {
    let mut w = Workspace::new();
    start(&w);
    w.apply("bind-b", "worker-b", binding(1, "worker-b"));
    w.apply("back-to-a", "worker-a", binding(2, "worker-a"));
    let unread = json!({"complete":false,"words":[]});
    assert_eq!(recent(&w), unread);
    let (a, b) = (
        w.directory.path().join("a.jsonl"),
        w.directory.path().join("b.jsonl"),
    );
    let said = |n: u8| typed("fixture-worker-a", &format!("a-{n}"), n, "Long ago.");
    log(&a, &(1..=25).map(said).collect::<Vec<_>>());
    log(&b, &[typed("fixture-worker-b", "b-1", 30, "Yesterday.")]);
    import(&w, &a);
    assert_eq!(recent(&w)["complete"], false);
    import(&w, &b);
    let shown = recent(&w);
    let words = shown["words"].as_array().unwrap();
    let ids: Vec<_> = words[..3]
        .iter()
        .map(|w| w["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, ["worker-b:b-1", "worker-a:a-25", "worker-a:a-24"]);
    assert_eq!(words.len(), 20);

    let mut rows: Vec<_> = (0..4000)
        .map(|n| {
            typed(
                "fixture-worker-a",
                &format!("many-{n}"),
                40,
                &"Many words. ".repeat(50),
            )
        })
        .collect();
    log(&a, &rows);
    import(&w, &a);
    let home = w.directory.path().join("state");
    std::fs::write(
        w.directory.path().join("state-home"),
        home.to_str().unwrap(),
    )
    .unwrap();
    hook(&home, &[("fixture-worker-a", &a, at(40))]);
    w.stop();
    w.start();
    for scope in ["", "other"] {
        let mut quickest = |actor: &str| {
            let read = |n: usize| {
                rows.push(typed(
                    "fixture-worker-a",
                    &format!("{actor}{scope}{n}"),
                    41,
                    "One more.",
                ));
                log(&a, &rows);
                let view = if scope.is_empty() { "first" } else { "board" };
                let start = Instant::now();
                let mut response = ureq::get(format!("{}/api/state", w.endpoint))
                    .header("AC-View", view)
                    .header("AC-Refresh", "1")
                    .header("AC-Scope", scope)
                    .header("AC-Base", "older")
                    .header("If-None-Match", "\"older\"")
                    .header("Authorization", w.authorization(actor))
                    .call()
                    .unwrap();
                response.body_mut().read_to_vec().unwrap();
                start.elapsed()
            };
            (0..5).map(read).min().unwrap()
        };
        let (without, with) = (quickest("worker-b"), quickest("commander"));
        eprintln!("{scope} without the archive {without:?}, with it {with:?}");
        assert!(
            with < without + Duration::from_millis(500),
            "{scope}: {without:?} {with:?}"
        );
    }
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
    let shown = terminal_until(&w, &["a-1"], &["a-1", "a-2"]);
    let events: Vec<_> = shown["statements"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["event"].as_str().unwrap())
        .collect();
    assert_eq!(events, ["a-1", "a-2"], "{shown}");
    assert_eq!(shown["captured_later"], 0, "{shown}");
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
