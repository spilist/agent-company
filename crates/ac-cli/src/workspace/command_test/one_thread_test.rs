use super::super::conversation::{binding, start, thread};
use super::super::*;
use serde_json::{Value, json};
use std::{
    fs,
    process::Command,
    time::{Duration, Instant},
};

const A: &str = "fixture-worker-a";
const TERMINAL: &str = "terminal-thread-worker-a";

fn typed(session: &str, uuid: &str, second: u8, text: &str) -> Value {
    json!({
        "parentUuid": "00000000-0000-4000-8000-0000000000aa", "isSidechain": false,
        "promptId": "00000000-0000-4000-8000-0000000000bb", "type": "user",
        "message": {"role": "user", "content": text}, "origin": {"kind": "human"},
        "turnOrigin": "human", "uuid": uuid, "timestamp": format!("2099-01-01T00:00:{second:02}.000Z"),
        "userType": "external", "entrypoint": "cli", "cwd": "/work/project",
        "sessionId": session, "version": "2.1.337", "gitBranch": "main"
    })
}

fn reply(uuid: &str, second: u8, text: &str) -> Value {
    json!({
        "type": "assistant", "isSidechain": false, "uuid": uuid, "sessionId": A,
        "timestamp": format!("2099-01-01T00:00:{second:02}.000Z"),
        "message": {"role": "assistant", "stop_reason": "end_turn", "content": [{"type": "text", "text": text}]}
    })
}

fn import(w: &Workspace, name: &str, rows: &[Value]) {
    let path = w.directory.path().join(format!("{name}.jsonl"));
    let rows: String = rows.iter().map(|row| format!("{row}\n")).collect();
    fs::write(&path, rows).unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_ac"));
    let command = command.args(["conversations", "import", "claude"]);
    success(command.arg(&w.store).arg(&path).output().unwrap());
}

fn copied(w: &Workspace, body: &str) -> Value {
    let until = Instant::now() + Duration::from_secs(30);
    loop {
        let view = w.show();
        let rows = view["comments"].as_array().unwrap();
        if rows.iter().any(|row| row["body"] == body) {
            return view;
        }
        assert!(Instant::now() < until, "{body} was not copied: {view}");
        std::thread::sleep(Duration::from_millis(100));
    }
}

fn comment<'a>(view: &'a Value, body: &str) -> &'a Value {
    view["comments"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["body"] == body)
        .unwrap_or_else(|| panic!("missing comment {body}: {view}"))
}

fn folds(w: &Workspace, id: &str) -> bool {
    let view = w.show_in_view("commander", "first");
    let rows: Vec<&Value> = view["recent"]["said"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|row| row["thread"] == id)
        .collect();
    assert!(!rows.is_empty(), "{view}");
    rows.iter()
        .all(|row| row["done"].as_bool().unwrap_or(false))
}

#[test]
fn a_promise_cites_terminal_words_and_their_finished_conversation_folds_once_main_moved() {
    let w = Workspace::new();
    start(&w);
    let asked = typed(A, "typed-1", 1, "Finish the report by Friday.");
    import(&w, "main", &[asked, reply("reply-1", 2, "I will.")]);
    let view = copied(&w, "I will.");
    let id = comment(&view, "Finish the report by Friday.")["id"].clone();
    assert!(!folds(&w, TERMINAL), "main's terminal is still going on");
    w.apply(
        "promise-terminal",
        "worker-a",
        json!({"operation":"promise","thread":TERMINAL,"source":id,
               "body":"I will finish it by Friday.","deadline":"2099-01-01T00:00:00Z"}),
    );
    w.apply("bind-b", "worker-b", binding(1, "worker-b"));
    assert!(!folds(&w, TERMINAL), "the promise is open");
    w.apply(
        "withdraw-terminal-promise",
        "worker-a",
        json!({"operation":"resolve_promise","thread":TERMINAL,
               "promise":"promise-terminal","reason":"The terminal answer settled it."}),
    );
    assert!(folds(&w, TERMINAL));
}

#[test]
fn terminal_words_reach_main_once_and_stay_open_until_someone_answers_them() {
    let w = Workspace::new();
    start(&w);
    let rows = [
        typed(A, "typed-1", 1, "Look at the board."),
        reply("reply-1", 2, "The board is fine."),
        typed(A, "typed-2", 3, "Look at the queue."),
    ];
    import(&w, "main", &rows);
    let view = copied(&w, "Look at the queue.");
    let open = comment(&view, "Look at the queue.")["id"].as_str().unwrap();
    for list in [
        &view["main_brief"]["instructions"],
        &view["owed_replies"],
        &view["home"]["requests"],
    ] {
        assert!(!list.to_string().contains(TERMINAL), "{list}");
    }
    let acked: i64 = rusqlite::Connection::open(w.store.join("journal.sqlite3"))
        .unwrap()
        .query_row(
            "SELECT COUNT(*) FROM workspace_acknowledgements WHERE session='worker-a' AND comment=?1",
            [open],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(acked, 1, "the words are not delivered back to main");
    w.apply(
        "typed-on-the-page",
        "commander",
        json!({"operation":"comment","thread":TERMINAL,"body":"Then clear it."}),
    );
    let view = w.show();
    for list in [&view["owed_replies"], &view["main_brief"]["instructions"]] {
        assert!(list.to_string().contains("typed-on-the-page"), "{view}");
    }
    let later = typed(A, "typed-3", 4, "And the board?");
    import(&w, "later", &[later]);
    let view = copied(&w, "And the board?");
    let owed = view["owed_replies"].to_string();
    assert!(owed.contains("typed-on-the-page"), "{owed}");
    let rows = view["comments"].as_array().unwrap().iter();
    let copies = rows.filter(|row| row["body"] == "The board is fine.");
    assert_eq!(copies.count(), 1, "a second pass adds nothing");
    w.apply("bind-b", "worker-b", binding(1, "worker-b"));
    assert!(!folds(&w, TERMINAL), "the last words have no answer");
    w.apply(
        "answer",
        "worker-b",
        json!({"operation":"comment","thread":TERMINAL,"body":"Both are fine."}),
    );
    assert!(folds(&w, TERMINAL));
}

#[test]
fn a_web_reply_first_leaves_the_later_terminal_answer_read() {
    let w = Workspace::new();
    start(&w);
    let asked = typed(A, "typed-1", 1, "Check the queue.");
    import(&w, "main", std::slice::from_ref(&asked));
    let source = comment(&copied(&w, "Check the queue."), "Check the queue.")["id"].clone();
    w.apply(
        "web-first",
        "worker-a",
        json!({"operation":"comment","thread":TERMINAL,"body":"Looking now.","in_reply_to":source}),
    );
    import(
        &w,
        "main",
        &[asked, reply("reply-1", 2, "The queue is empty.")],
    );
    copied(&w, "The queue is empty.");
    let row = w.show_in_view("commander", "first")["recent"]["said"][0].take();
    assert_eq!(row["id"], source);
    assert_eq!(row["answer"]["text"], json!("The queue is empty."));
    assert_eq!(row["answer"]["unseen"], json!(false));
}

#[test]
fn only_what_the_seat_holder_heard_since_taking_it_is_copied() {
    let w = Workspace::new();
    start(&w);
    let mut earlier = typed(A, "typed-0", 0, "Before it was main.");
    earlier["timestamp"] = json!("2000-01-01T00:00:00.000Z");
    let during = typed(A, "typed-1", 1, "While it was main.");
    import(&w, "main", &[earlier.clone(), during.clone()]);
    copied(&w, "While it was main.");
    w.apply("bind-b", "worker-b", binding(1, "worker-b"));
    let after = typed(A, "typed-2", 2, "After it left.");
    import(&w, "main", &[earlier, during, after]);
    let next = typed("fixture-worker-b", "typed-b", 3, "To the next main.");
    import(&w, "next", &[next]);
    let said = copied(&w, "To the next main.")["comments"].to_string();
    assert!(said.contains("While it was main."), "{said}");
    assert!(!said.contains("Before it was main."), "{said}");
    assert!(!said.contains("After it left."), "{said}");
}

fn last_words_reach_the_next_main(copied_before_the_move: bool) {
    let w = Workspace::new();
    start(&w);
    let journal = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    let seated = |key: &str| -> String {
        let sql =
            "SELECT json_extract(receipt,'$.recorded_at') FROM workspace_requests WHERE key=?1";
        journal.query_row(sql, [key], |row| row.get(0)).unwrap()
    };
    let mut rows = [
        typed(A, "typed-1", 0, "Is the queue clear?"),
        reply("reply-1", 0, "It is clear."),
        typed(A, "typed-2", 0, "Then start the next one."),
        typed(A, "typed-3", 0, "And in the second tenure."),
        typed(A, "typed-4", 1, "After it left."),
    ];
    for row in &mut rows[..3] {
        row["timestamp"] = json!(seated("bind-a"));
    }
    if copied_before_the_move {
        import(&w, "main", &rows[..3]);
        copied(&w, "Then start the next one.");
    }
    w.apply("bind-b", "worker-b", binding(1, "worker-b"));
    w.apply("bind-a-again", "worker-a", binding(2, "worker-a"));
    rows[3]["timestamp"] = json!(seated("bind-a-again"));
    w.apply("bind-b-again", "worker-b", binding(3, "worker-b"));
    import(&w, "main", &rows);
    copied(&w, "Then start the next one.");
    let view = copied(&w, "And in the second tenure.");
    let said = view["comments"].to_string();
    assert!(said.contains("It is clear."), "{said}");
    assert!(!said.contains("After it left."), "{said}");
    let unread = |text: &str| {
        let words = comment(&view, text)["id"].as_str().unwrap();
        let pending = view["delivery"]["pending"].as_array().unwrap().iter();
        pending
            .filter(|row| row["session"] == "worker-b")
            .any(|row| row["messages"].to_string().contains(words))
    };
    assert!(!unread("Is the queue clear?"), "{}", view["delivery"]);
    assert!(unread("Then start the next one."), "{}", view["delivery"]);
    assert!(unread("And in the second tenure."), "{}", view["delivery"]);
}

#[test]
fn unanswered_last_words_reach_the_next_main_whether_copied_before_or_after_the_seat_moved() {
    last_words_reach_the_next_main(true);
    last_words_reach_the_next_main(false);
}

#[test]
fn taskless_conversation_folds_on_reply_and_reopens_on_new_speech() {
    let w = Workspace::new();
    start(&w);
    let created = w.apply(
        "topic",
        "commander",
        json!({"operation":"discuss","target":{"kind":"main"},"body":"A taskless matter.","session":null}),
    );
    let id = created["result"]["thread"].as_str().unwrap().to_owned();
    assert!(!folds(&w, &id));
    w.apply(
        "plain-reply",
        "worker-a",
        json!({"operation":"comment","thread":id,"body":"Handled it in the plain reply."}),
    );
    assert!(folds(&w, &id));
    w.apply(
        "new-commander",
        "commander",
        json!({"operation":"comment","thread":id,"body":"Thanks; also check this."}),
    );
    assert!(!folds(&w, &id));
    w.apply(
        "linked-answer",
        "worker-a",
        json!({"operation":"comment","thread":id,"body":"Checked and done.","in_reply_to":"new-commander"}),
    );
    assert!(folds(&w, &id));
    let question = w.apply(
        "open-question",
        "worker-a",
        json!({"operation":"question","thread":id,"basis":thread(&w, &id)["basis"],
               "body":"Still decide this?","options":["Yes","No"],"respondent":"commander","affects":[],"supersedes":null}),
    );
    assert!(!folds(&w, &id));
    let basis = w.show()["questions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|q| q["id"] == question["result"]["id"])
        .unwrap()["response_basis"]
        .clone();
    w.apply(
        "answer-open",
        "commander",
        json!({"operation":"answer","thread":id,"question":question["result"]["id"],"basis":basis,"body":"Yes"}),
    );
    assert!(
        !folds(&w, &id),
        "the answer is owed a reply like any message"
    );
    w.apply(
        "heard",
        "worker-a",
        json!({"operation":"comment","thread":id,"body":"Going with yes."}),
    );
    assert!(folds(&w, &id));
}
