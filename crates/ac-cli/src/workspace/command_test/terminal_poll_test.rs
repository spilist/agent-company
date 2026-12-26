use super::*;
use std::{
    fs,
    io::Write,
    time::{Duration, Instant},
};

fn backlog(size: usize) {
    let (w, home) = watched();
    w.apply("bind-b", "worker-b", binding(1, "worker-b"));
    let _journal = w.hold_revision();
    let a = home.join("a.jsonl");
    let b = home.join("b.jsonl");
    for (session, path) in [(A, &a), (B, &b)] {
        let first = typed(session, "old", 1, "Old");
        log(path, std::slice::from_ref(&first));
        import(&w, path);
        let new = typed(session, "new", 5, "New");
        append(path, &format!("{}{new}\n", " ".repeat(size)));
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
    words(&body["terminal"])
}

fn append(path: &Path, text: &str) {
    let mut file = fs::OpenOptions::new().append(true).open(path).unwrap();
    write!(file, "{text}").unwrap();
}

#[test]
fn a_growing_log_shows_its_finished_lines_and_never_calls_an_unread_input_zero() {
    let (w, home) = watched();
    let _journal = w.hold_revision();
    let path = home.join("a.jsonl");
    let told = |body: &Value| {
        let terminal = &body["terminal"];
        let reach = reach_of(terminal, A);
        assert_eq!(terminal["captured_later"], reach["captured_later"]);
        assert_eq!(reach["log"], "matches", "{body}");
        reach["captured_later"].clone()
    };
    let marked = |uuid: &str, second: u8| {
        let mut row = typed(A, uuid, second, "Headless SDK row.");
        row["promptSource"] = json!("sdk");
        row
    };
    let snapshots = || -> i64 {
        rusqlite::Connection::open(w.store.join("conversations.sqlite3"))
            .unwrap()
            .query_row("SELECT count(*) FROM snapshots", [], |r| r.get(0))
            .unwrap()
    };

    hook(&home, &[(A, &path, at(5))]);
    let absent = |body: &Value| behind(&body["terminal"], &[]);
    let (tag, _) = settled(&w, None, absent, absent);
    log(&path, &[typed(A, "first", 5, "First.")]);
    append(&path, &typed(A, "last", 6, "Last.").to_string());
    let (tag, body) = settled(
        &w,
        Some(tag),
        |body| absent(body) || behind(&body["terminal"], &["first"]),
        |body| events(body) == ["first"],
    );
    assert_eq!(told(&body), Value::Null, "no hook is newer: {body}");

    hook(&home, &[(A, &path, at(6))]);
    let (tag, body) = settled(&w, Some(tag), one, |body| events(body) == ["first"]);
    assert_eq!(told(&body), 1);

    let second = typed(A, "second", 6, "Second.");
    let third = typed(A, "third", 6, "Third.");
    append(&path, &format!("\n{second}\n{third}"));
    let finished = ["first", "last", "second"];
    let (tag, body) = settled(
        &w,
        Some(tag),
        |body| behind(&body["terminal"], &["first"]) || behind(&body["terminal"], &finished),
        |body| events(body) == finished,
    );
    assert_eq!(told(&body), Value::Null, "{body}");

    append(&path, "\n");
    let all = ["first", "last", "second", "third"];
    let (tag, body) = settled(
        &w,
        Some(tag),
        |body| behind(&body["terminal"], &finished) || current(&body["terminal"], &all),
        |body| events(body) == all,
    );
    assert_eq!(told(&body), 0);

    let before = snapshots();
    append(&path, &format!("{}\n", marked("m-1", 7)));
    hook(&home, &[(A, &path, at(8))]);
    let (tag, body) = settled(
        &w,
        Some(tag),
        |body| behind(&body["terminal"], &all),
        |_| true,
    );
    assert_eq!(told(&body), Value::Null, "the hook is newer: {body}");
    append(&path, &marked("m-2", 8).to_string());
    let (tag, body) = settled(&w, Some(tag), one, |body| events(body) == all);
    assert_eq!(told(&body), 1);
    append(&path, "\n");
    settled(
        &w,
        Some(tag),
        |body| current(&body["terminal"], &all),
        |_| true,
    );
    assert_eq!(snapshots(), before);
}

fn said(uuid: &str, second: u8, stop: &str, text: &str) -> Value {
    json!({
        "parentUuid": "00000000-0000-4000-8000-0000000000aa", "isSidechain": false, "type": "assistant",
        "message": {"role": "assistant", "stop_reason": stop, "content": [{"type": "text", "text": text}]},
        "uuid": uuid, "timestamp": format!("2026-12-08T00:00:{second:02}.000Z"), "sessionId": A
    })
}

#[test]
fn recent_answers_each_terminal_message_with_only_the_reply_that_closed_its_turn() {
    let (w, home) = watched();
    let path = home.join("a.jsonl");
    let mut rows = vec![
        typed(A, "first", 1, "First question."),
        said("note", 2, "tool_use", "Looking."),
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

    let mut notice = typed(A, "notice", 4, "A task finished.");
    notice["origin"] = json!({"kind": "task-notification"});
    notice["promptSource"] = json!("system");
    rows.extend([
        said("reply", 3, "end_turn", "The first answer."),
        notice,
        said("noticed", 5, "end_turn", "About the notification."),
    ]);
    log(&path, &rows);
    let until = Instant::now() + Duration::from_secs(30);
    while answers() != [json!("The first answer.")] {
        assert!(Instant::now() < until, "{:?}", answers());
        std::thread::sleep(Duration::from_millis(100));
    }

    rows.extend([
        typed(A, "second", 6, "Second question."),
        typed(A, "third", 7, "Third question."),
        said("both", 8, "end_turn", "The third answer."),
        typed(A, "fourth", 7, "Fourth question."),
    ]);
    log(&path, &rows);
    import(&w, &path);
    assert_eq!(
        answers(),
        [
            json!("The first answer."),
            Value::Null,
            json!("The third answer."),
            Value::Null
        ]
    );

    let queued = |uuid: &str, second: u8| {
        json!({
            "parentUuid": "00000000-0000-4000-8000-0000000000aa", "isSidechain": false, "type": "attachment",
            "attachment": {"type": "queued_command", "commandMode": "prompt", "prompt": "Meanwhile.", "origin": {"kind": "human"}},
            "uuid": uuid, "timestamp": format!("2026-12-08T00:00:{second:02}.000Z"), "sessionId": A
        })
    };
    rows.extend([
        said("fourth-reply", 9, "end_turn", "The fourth answer."),
        queued("in-notice-turn", 10),
        queued("in-notice-turn-too", 11),
        said(
            "about-notice",
            12,
            "end_turn",
            "About another notification.",
        ),
        typed(A, "fifth", 13, "Fifth question."),
        queued("in-fifth-turn", 14),
        said("together", 15, "end_turn", "The joined answer."),
    ]);
    log(&path, &rows);
    import(&w, &path);
    assert_eq!(
        answers()[3..],
        [
            json!("The fourth answer."),
            Value::Null,
            Value::Null,
            Value::Null,
            json!("The joined answer.")
        ]
    );
    let shown = w.show()["terminal"]["statements"].to_string();
    assert!(!shown.contains("The first answer."), "{shown}");
}
