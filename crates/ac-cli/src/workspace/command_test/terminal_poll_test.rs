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

fn partial(archive: bool, mixed: bool) {
    let (w, home) = setup();
    let _journal = w.hold_revision();
    let path = home.join("a.jsonl");
    let mut rows = vec![typed(A, "first", 5, "First")];
    if archive {
        log(&path, &rows);
        import(&w, &path);
    }
    if mixed {
        rows.push(typed(A, "middle", 5, "Middle"));
    }
    log(&path, &rows);
    let mut file = fs::OpenOptions::new().append(true).open(&path).unwrap();
    write!(file, "{}", typed(A, "last", 5, "Last")).unwrap();
    hook(&home, &[(A, &path, at(5))]);
    let before: &[&str] = if archive { &["first"] } else { &[] };
    let complete: &[&str] = if mixed {
        &["first", "middle"]
    } else {
        &["first"]
    };
    let last = [complete, &["last"]].concat();
    let (tag, _) = settled(
        &w,
        None,
        |body| behind(&body["terminal"], before) || behind(&body["terminal"], complete),
        |body| events(body) == complete,
    );
    writeln!(file).unwrap();
    if mixed || !archive {
        std::thread::sleep(Duration::from_secs(11));
    }
    let (_, body) = settled(
        &w,
        Some(tag),
        |body| behind(&body["terminal"], complete) || current(&body["terminal"], &last),
        |body| events(body) == last,
    );
    assert_eq!(body["terminal"]["captured_later"], 0);
}

#[test]
fn partial_tail_variants() {
    for (archive, mixed) in [(true, false), (true, true), (false, false)] {
        partial(archive, mixed);
    }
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
fn positive_hook_survives_a_partial_last_line_until_the_line_ends() {
    let (w, home) = setup();
    let _journal = w.hold_revision();
    let path = home.join("a.jsonl");
    log(&path, &[typed(A, "first", 1, "First archived word.")]);
    import(&w, &path);
    let mut file = fs::OpenOptions::new().append(true).open(&path).unwrap();
    write!(file, "{}", typed(A, "last", 6, "Last terminal word.")).unwrap();
    hook(&home, &[(A, &path, at(6))]);
    let (tag, body) = settle(&w, |body| {
        let reach = reach_of(&body["terminal"], A);
        one(body)
            && events(body) == ["first"]
            && reach["captured_later"] == 1
            && reach["log"] == "matches"
    });
    assert_eq!(events(&body), ["first"], "{body}");
    assert_eq!(body["terminal"]["captured_later"], 1, "{body}");
    assert_eq!(
        reach_of(&body["terminal"], A)["captured_later"],
        1,
        "{body}"
    );
    assert_eq!(reach_of(&body["terminal"], A)["log"], "matches", "{body}");
    writeln!(file).unwrap();
    let (_, body) = settled(
        &w,
        Some(tag),
        |body| {
            behind(&body["terminal"], &["first"])
                || current(&body["terminal"], &["first", "last"])
                    && reach_of(&body["terminal"], A)["captured_later"] == 0
        },
        |body| events(body) == ["first", "last"],
    );
    assert_eq!(body["terminal"]["captured_later"], 0, "{body}");
    assert_eq!(
        reach_of(&body["terminal"], A)["captured_later"],
        0,
        "{body}"
    );
}

#[test]
fn completed_row_before_a_partial_last_line_is_shown_without_hiding_the_partial_input() {
    let (w, home) = setup();
    let _journal = w.hold_revision();
    let path = home.join("a.jsonl");
    log(&path, &[typed(A, "first", 1, "First archived word.")]);
    import(&w, &path);
    let mut file = fs::OpenOptions::new().append(true).open(&path).unwrap();
    write!(
        file,
        "{}\n{}",
        typed(A, "second", 6, "Second complete word."),
        typed(A, "third", 7, "Third partial word.")
    )
    .unwrap();
    hook(&home, &[(A, &path, at(6)), (A, &path, at(7))]);
    let (tag, body) = settled(
        &w,
        None,
        |body| {
            behind(&body["terminal"], &["first"])
                || (one(body)
                    && events(body) == ["first", "second"]
                    && reach_of(&body["terminal"], A)["captured_later"] == 1)
        },
        |body| events(body) == ["first", "second"],
    );
    assert_eq!(body["terminal"]["captured_later"], 1, "{body}");
    assert_eq!(
        reach_of(&body["terminal"], A)["captured_later"],
        1,
        "{body}"
    );
    writeln!(file).unwrap();
    std::thread::sleep(Duration::from_secs(11));
    let (_, body) = settled(
        &w,
        Some(tag),
        |body| {
            behind(&body["terminal"], &["first", "second"])
                || current(&body["terminal"], &["first", "second", "third"])
        },
        |body| events(body) == ["first", "second", "third"],
    );
    assert_eq!(body["terminal"]["captured_later"], 0, "{body}");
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
    write!(file, "{}", marked("m-1", 6, "Headless SDK row.")).unwrap();
    hook(&home, &[(A, &path, at(6))]);
    let (tag, body) = settle(&w, |body| one(body) && events(body) == ["first"]);
    assert_eq!(events(&body), ["first"], "{body}");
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
        |body| current(&body["terminal"], &["first"]),
        |body| body["terminal"]["captured_later"] == 0,
    );
    assert_eq!(events(&body), ["first"], "{body}");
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

fn said(uuid: &str, parent: &str, second: u8, stop: &str, text: &str) -> Value {
    json!({
        "parentUuid": parent, "isSidechain": false, "type": "assistant",
        "message": {"role": "assistant", "stop_reason": stop, "content": [{"type": "text", "text": text}]},
        "uuid": uuid, "timestamp": format!("2026-12-08T00:00:{second:02}.000Z"), "sessionId": A
    })
}

fn under(parent: &str, mut row: Value) -> Value {
    row["parentUuid"] = json!(parent);
    row
}

fn notice(uuid: &str, parent: &str, second: u8) -> Value {
    let mut row = under(parent, typed(A, uuid, second, "A task finished."));
    row["origin"] = json!({"kind": "task-notification"});
    row["promptSource"] = json!("system");
    row
}

fn queued(uuid: &str, parent: &str, second: u8) -> Value {
    json!({
        "parentUuid": parent, "isSidechain": false, "type": "attachment",
        "attachment": {"type": "queued_command", "commandMode": "prompt", "prompt": "Meanwhile.", "origin": {"kind": "human"}},
        "uuid": uuid, "timestamp": format!("2026-12-08T00:00:{second:02}.000Z"), "sessionId": A
    })
}

fn finished(uuid: &str, parent: &str, second: u8, call: &str) -> Value {
    let mut row = queued(uuid, parent, second);
    row["attachment"] = json!({"type": "queued_command", "commandMode": "task-notification",
        "prompt": format!("<task-notification><tool-use-id>{call}</tool-use-id></task-notification>")});
    row
}

#[test]
fn recent_answers_each_terminal_message_with_only_the_reply_on_its_own_branch() {
    let (w, home) = setup();
    let path = home.join("a.jsonl");
    let mut rows = vec![
        typed(A, "first", 1, "First question."),
        said("note", "first", 2, "tool_use", "Looking."),
    ];
    log(&path, &rows);
    import(&w, &path);
    hook(&home, &[(A, &path, at(1))]);
    let answers = || -> Vec<Value> {
        let terminal = super::recent(&w);
        let words = terminal["words"].as_array().unwrap();
        words.iter().rev().map(|w| w["answer"].clone()).collect()
    };
    assert_eq!(answers(), [Value::Null], "a note on the way is no answer");

    let tool = json!({
        "parentUuid": "note", "isSidechain": false, "type": "user", "sourceToolAssistantUUID": "note",
        "message": {"role": "user", "content": [{"type": "tool_result", "content": "ok"}]},
        "uuid": "tool", "timestamp": "2026-12-08T00:00:02.500Z", "sessionId": A
    });
    rows.extend([
        tool,
        said("reply", "tool", 3, "end_turn", "The first answer."),
        notice("notice", "reply", 4),
        said(
            "noticed",
            "notice",
            5,
            "end_turn",
            "About the notification.",
        ),
    ]);
    log(&path, &rows);
    let until = Instant::now() + Duration::from_secs(30);
    while answers() != [json!("The first answer.")] {
        assert!(Instant::now() < until, "{:?}", answers());
        std::thread::sleep(Duration::from_millis(100));
    }

    rows.extend([
        under("noticed", typed(A, "lost", 6, "Second question.")),
        said("again", "tool", 7, "end_turn", "Another first answer."),
        under("again", typed(A, "third", 8, "Third question.")),
        queued("fourth", "third", 9),
        said("both", "fourth", 10, "end_turn", "The joined answer."),
        notice("second-notice", "both", 11),
        queued("in-notice-turn", "second-notice", 12),
        said(
            "about-notice",
            "in-notice-turn",
            13,
            "end_turn",
            "About it.",
        ),
    ]);
    let mut launch = said("launch", "asks-own", 15, "tool_use", "Starting.");
    launch["message"]["content"] =
        json!([{"type": "tool_use", "id": "toolu_own", "name": "Bash", "input": {}}]);
    rows.extend([
        under("about-notice", typed(A, "asks-own", 14, "Run it.")),
        launch,
        finished("own-done", "launch", 16, "toolu_own"),
        said("own-reply", "own-done", 17, "end_turn", "It ran."),
        under("own-reply", typed(A, "asks-other", 18, "Another question.")),
        finished("other-done", "asks-other", 19, "toolu_own"),
        said(
            "other-reply",
            "other-done",
            20,
            "end_turn",
            "That earlier run ended.",
        ),
    ]);
    log(&path, &rows);
    import(&w, &path);
    assert_eq!(
        answers(),
        [
            json!("The first answer."),
            Value::Null,
            Value::Null,
            json!("The joined answer."),
            Value::Null,
            json!("It ran."),
            Value::Null
        ]
    );
    let shown = w.show()["terminal"]["statements"].to_string();
    assert!(!shown.contains("The first answer."), "{shown}");
}
