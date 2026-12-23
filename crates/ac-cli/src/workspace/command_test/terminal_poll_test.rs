use super::*;
use std::{
    fs,
    io::Write,
    time::{Duration, Instant},
};

const A: &str = "fixture-worker-a";
const B: &str = "fixture-worker-b";

fn setup() -> (Workspace, std::path::PathBuf) {
    let mut w = Workspace::new();
    let home = w.directory.path().join("state");
    fs::create_dir_all(&home).unwrap();
    fs::write(
        w.directory.path().join("state-home"),
        home.to_str().unwrap(),
    )
    .unwrap();
    w.stop();
    w.start();
    start(&w);
    (w, home)
}

fn settle(w: &Workspace, counted: impl Fn(&Value) -> bool) -> (String, Value) {
    settled(w, None, counted, |_| true)
}

#[test]
fn mixed_tail() {
    let (w, home) = setup();
    let _journal = w.hold_revision();
    let path = home.join("a.jsonl");
    let mut rows = vec![typed(A, "first", 5, "First")];
    log(&path, &rows);
    import(&w, &path);
    rows.push(typed(A, "middle", 5, "Middle"));
    log(&path, &rows);
    let mut file = fs::OpenOptions::new().append(true).open(&path).unwrap();
    write!(file, "{}", typed(A, "last", 5, "Last")).unwrap();
    hook(&home, &[(A, &path, at(5))]);
    let complete = ["first", "middle"];
    let last = ["first", "middle", "last"];
    let (tag, _) = settled(
        &w,
        None,
        |body| behind(&body["terminal"], &["first"]) || behind(&body["terminal"], &complete),
        |body| events(body) == complete,
    );
    writeln!(file).unwrap();
    std::thread::sleep(Duration::from_secs(11));
    let (_, body) = settled(
        &w,
        Some(tag),
        |body| behind(&body["terminal"], &complete) || current(&body["terminal"], &last),
        |body| events(body) == last,
    );
    assert_eq!(body["terminal"]["captured_later"], 0);
}

#[test]
fn hook_before_file() {
    let (w, home) = setup();
    let _journal = w.hold_revision();
    let path = home.join("a.jsonl");
    hook(&home, &[(A, &path, at(5))]);
    let (tag, _) = settle(&w, |body| events(body).is_empty());
    log(&path, &[typed(A, "late", 5, "Arrived")]);
    settled(
        &w,
        Some(tag),
        |body| behind(&body["terminal"], &[]) || words(&body["terminal"]) == ["late"],
        |body| events(body) == ["late"],
    );
}

fn backlog(size: usize) {
    let (w, home) = setup();
    w.apply("bind-b", "worker-b", binding(1, "worker-b"));
    let _journal = w.hold_revision();
    let a = home.join("a.jsonl");
    let b = home.join("b.jsonl");
    for (session, path) in [(A, &a), (B, &b)] {
        let first = typed(session, "old", 1, "Old");
        log(path, std::slice::from_ref(&first));
        import(&w, path);
        let mut file = fs::OpenOptions::new().append(true).open(path).unwrap();
        writeln!(
            file,
            "{}{}",
            " ".repeat(size),
            typed(session, "new", 5, "New")
        )
        .unwrap();
    }
    hook(&home, &[(A, &a, at(5)), (B, &b, at(5))]);
    let lock = rusqlite::Connection::open(w.store.join("conversations.sqlite3")).unwrap();
    if size > 1024 * 1024 {
        lock.execute_batch("BEGIN IMMEDIATE").unwrap();
    }
    let start = Instant::now();
    let (_, mut tag, body) = state(&w, None);
    drop(lock);
    assert!(start.elapsed() < Duration::from_secs(4));
    let count = |body: &Value| body["terminal"]["statements"].as_array().unwrap().len();
    assert_eq!(
        events(&body).iter().filter(|e| *e == "old").count(),
        2,
        "{body}"
    );
    if size > 1024 * 1024 {
        assert_eq!(count(&body), 2);
    } else {
        assert!(count(&body) < 4, "{body}");
    }
    let until = Instant::now() + Duration::from_secs(15);
    loop {
        assert!(Instant::now() < until);
        std::thread::sleep(Duration::from_millis(100));
        let (status, next, body) = state(&w, tag.as_deref());
        if status == 200 {
            tag = next;
            if count(&body) == 4 {
                assert_eq!(body["terminal"]["captured_later"], 0);
                return;
            }
        }
    }
}
#[test]
fn aggregate_backlog() {
    backlog(600 * 1024);
}
#[test]
fn oversized_backlog() {
    backlog(1100 * 1024);
}

fn events(body: &Value) -> Vec<String> {
    body["terminal"]["statements"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["event"].as_str().unwrap().to_owned())
        .collect()
}

#[test]
fn a_partial_tail_without_a_positive_hook_is_unknown_not_zero() {
    let (w, home) = setup();
    let _journal = w.hold_revision();
    let path = home.join("a.jsonl");
    log(&path, &[typed(A, "first", 5, "First.")]);
    import(&w, &path);
    let mut file = fs::OpenOptions::new().append(true).open(&path).unwrap();
    write!(file, "{}", typed(A, "last", 5, "Last")).unwrap();
    hook(&home, &[(A, &path, at(5))]);
    let shown = w.show()["terminal"].clone();
    assert_eq!(
        shown["statements"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| s["event"].as_str().unwrap())
            .collect::<Vec<_>>(),
        ["first"],
        "{shown}"
    );
    assert_eq!(shown["captured_later"], Value::Null, "{shown}");
    assert_eq!(
        reach_of(&shown, A)["captured_later"],
        Value::Null,
        "{shown}"
    );
    assert_eq!(reach_of(&shown, A)["log"], "matches", "{shown}");
}

fn marked(uuid: &str, second: u8, text: &str) -> Value {
    serde_json::json!({
        "parentUuid": "00000000-0000-4000-8000-0000000000aa", "isSidechain": false,
        "promptId": "00000000-0000-4000-8000-0000000000bb", "type": "user",
        "message": {"role": "user", "content": text}, "origin": {"kind": "human"},
        "promptSource": "sdk", "turnOrigin": "human", "uuid": uuid,
        "timestamp": format!("2026-12-08T00:00:{second:02}.000Z"), "userType": "external",
        "entrypoint": "cli", "cwd": "/work/project", "sessionId": A,
        "version": "2.1.337", "gitBranch": "main"
    })
}

#[test]
fn completing_a_partial_marked_line_clears_confirmed_pending_on_a_conditional_poll() {
    let (w, home) = setup();
    let _journal = w.hold_revision();
    let path = home.join("a.jsonl");
    log(&path, &[typed(A, "first", 1, "First archived word.")]);
    import(&w, &path);
    let mut file = fs::OpenOptions::new().append(true).open(&path).unwrap();
    writeln!(file, "{}", typed(A, "next", 3, "Next")).unwrap();
    write!(file, "{}", marked("m-1", 6, "Headless SDK row.")).unwrap();
    hook(&home, &[(A, &path, at(3)), (A, &path, at(6))]);
    let (tag, body) = settled(
        &w,
        None,
        |body| behind(&body["terminal"], &["first"]) || one(body),
        |body| events(body) == ["first", "next"],
    );
    assert_eq!(body["terminal"]["captured_later"], 1, "{body}");
    let snapshots = || -> i64 {
        rusqlite::Connection::open(w.store.join("conversations.sqlite3"))
            .unwrap()
            .query_row("SELECT count(*) FROM snapshots", [], |r| r.get(0))
            .unwrap()
    };
    let before = snapshots();
    writeln!(file).unwrap();
    let (_, body) = settled(
        &w,
        Some(tag),
        |body| current(&body["terminal"], &["first", "next"]),
        |body| body["terminal"]["captured_later"] == 0,
    );
    assert_eq!(events(&body), ["first", "next"], "{body}");
    assert_eq!(
        reach_of(&body["terminal"], A)["captured_later"],
        0,
        "{body}"
    );
    assert_eq!(snapshots(), before, "{body}");
}

#[test]
fn a_complete_marked_row_does_not_hide_a_later_hook_observation_as_zero() {
    let (w, home) = setup();
    let _journal = w.hold_revision();
    let path = home.join("a.jsonl");
    log(&path, &[typed(A, "first", 1, "First archived word.")]);
    import(&w, &path);
    log(
        &path,
        &[
            typed(A, "first", 1, "First archived word."),
            marked("m-1", 5, "Headless SDK row."),
        ],
    );
    hook(&home, &[(A, &path, at(6))]);
    let snapshots = || -> i64 {
        rusqlite::Connection::open(w.store.join("conversations.sqlite3"))
            .unwrap()
            .query_row("SELECT count(*) FROM snapshots", [], |r| r.get(0))
            .unwrap()
    };
    let before = snapshots();
    let shown = w.show()["terminal"].clone();
    assert_eq!(
        shown["statements"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| s["event"].as_str().unwrap())
            .collect::<Vec<_>>(),
        ["first"],
        "{shown}"
    );
    assert_eq!(shown["captured_later"], Value::Null, "{shown}");
    assert_eq!(
        reach_of(&shown, A)["captured_later"],
        Value::Null,
        "{shown}"
    );
    assert_eq!(snapshots(), before, "{shown}");
}
