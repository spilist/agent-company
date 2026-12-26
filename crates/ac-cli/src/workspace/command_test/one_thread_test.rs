use super::super::conversation::{binding, start};
use super::super::*;
use serde_json::{Value, json};
use std::{
    fs,
    path::Path,
    process::Command,
    time::{Duration, Instant},
};

fn typed(session: &str, uuid: &str, second: u8, text: &str, automated: bool) -> Value {
    let origin = if automated {
        json!({"kind": "task-notification", "producer": "session-task", "runId": "0aaaaaaaa-00000000"})
    } else {
        json!({"kind": "human"})
    };
    json!({
        "parentUuid": "00000000-0000-4000-8000-0000000000aa", "isSidechain": false,
        "promptId": "00000000-0000-4000-8000-0000000000bb", "type": "user",
        "message": {"role": "user", "content": text}, "origin": origin,
        "turnOrigin": if automated { "task-notification" } else { "human" },
        "uuid": uuid, "timestamp": format!("2099-01-01T00:00:{second:02}.000Z"),
        "userType": "external", "entrypoint": "cli", "cwd": "/work/project",
        "sessionId": session, "version": "2.1.337", "gitBranch": "main"
    })
}

fn reply(session: &str, uuid: &str, second: u8, text: &str) -> Value {
    json!({
        "type": "assistant", "isSidechain": false, "uuid": uuid, "sessionId": session,
        "timestamp": format!("2099-01-01T00:00:{second:02}.000Z"),
        "message": {"role": "assistant", "stop_reason": "end_turn", "content": [{"type": "text", "text": text}]}
    })
}

fn write_log(path: &Path, rows: &[Value]) {
    fs::write(
        path,
        rows.iter()
            .map(|row| format!("{row}\n"))
            .collect::<String>(),
    )
    .unwrap();
}

fn import(w: &Workspace, path: &Path) {
    let output = Command::new(env!("CARGO_BIN_EXE_ac"))
        .args(["conversations", "import", "claude"])
        .arg(&w.store)
        .arg(path)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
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

fn thread<'a>(view: &'a Value, id: &str) -> &'a Value {
    view["threads"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["id"] == id)
        .unwrap_or_else(|| panic!("missing thread {id}: {view}"))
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
fn terminal_words_are_ordinary_promise_sources_and_answers_fold_with_new_speech() {
    let w = Workspace::new();
    start(&w);
    let path = w.directory.path().join("main.jsonl");
    write_log(
        &path,
        &[
            typed(
                "fixture-worker-a",
                "typed-1",
                1,
                "Finish the report by Friday.",
                false,
            ),
            typed("fixture-worker-a", "auto-1", 1, "A task finished.", true),
        ],
    );
    import(&w, &path);
    let view = copied(&w, "Finish the report by Friday.");
    let commander = comment(&view, "Finish the report by Friday.");
    assert_eq!(commander["actor"], json!("commander"));
    assert_eq!(commander["thread"], json!("terminal-thread-worker-a"));
    assert!(
        view["comments"]
            .as_array()
            .unwrap()
            .iter()
            .all(|row| row["body"] != "A task finished.")
    );
    let id = commander["id"].as_str().unwrap().to_owned();
    let first = w.show_in_view("commander", "first");
    let row = first["recent"]["said"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["id"] == id)
        .unwrap();
    assert_eq!(row["thread"], json!("terminal-thread-worker-a"));
    assert_eq!(row.get("answer"), None);
    assert!(!row["done"].as_bool().unwrap_or(false));

    w.apply(
        "promise-terminal",
        "worker-a",
        json!({"operation":"promise","thread":"terminal-thread-worker-a","source":id,
               "body":"I will finish it by Friday.","deadline":"2099-01-01T00:00:00Z"}),
    );
    let acked: i64 = rusqlite::Connection::open(w.store.join("journal.sqlite3"))
        .unwrap()
        .query_row(
            "SELECT COUNT(*) FROM workspace_acknowledgements WHERE session='worker-a' AND comment=?1",
            [&id],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(
        acked, 1,
        "the terminal utterance is not delivered back to main"
    );

    write_log(
        &path,
        &[
            typed(
                "fixture-worker-a",
                "typed-1",
                1,
                "Finish the report by Friday.",
                false,
            ),
            reply(
                "fixture-worker-a",
                "reply-1",
                2,
                "I will finish it by Friday.",
            ),
            typed("fixture-worker-a", "auto-1", 3, "A task finished.", true),
        ],
    );
    import(&w, &path);
    let view = copied(&w, "I will finish it by Friday.");
    let answer = comment(&view, "I will finish it by Friday.");
    assert_eq!(answer["actor"], json!("worker-a"));
    let outcome = view["message_outcomes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["source"] == id)
        .expect("terminal reply records an outcome");
    assert_eq!(outcome["kind"], json!("answered"));
    assert_eq!(outcome["reference"], answer["id"]);
    let row = w.show_in_view("commander", "first")["recent"]["said"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["id"] == id)
        .unwrap()
        .clone();
    assert_eq!(row["answer"]["text"], json!("I will finish it by Friday."));
    assert!(!row["done"].as_bool().unwrap_or(false));
    assert!(!folds(&w, "terminal-thread-worker-a"));
    w.apply(
        "withdraw-terminal-promise",
        "worker-a",
        json!({"operation":"resolve_promise","thread":"terminal-thread-worker-a",
               "promise":"promise-terminal","reason":"The terminal answer settled it."}),
    );
    assert!(folds(&w, "terminal-thread-worker-a"));
    let row = w.show_in_view("commander", "first")["recent"]["said"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["id"] == id)
        .unwrap()
        .clone();
    assert_eq!(row["done"], json!(true));

    write_log(
        &path,
        &[
            typed(
                "fixture-worker-a",
                "typed-1",
                1,
                "Finish the report by Friday.",
                false,
            ),
            reply(
                "fixture-worker-a",
                "reply-1",
                2,
                "I will finish it by Friday.",
            ),
            typed(
                "fixture-worker-a",
                "typed-2",
                4,
                "And send it to me.",
                false,
            ),
        ],
    );
    import(&w, &path);
    let view = copied(&w, "And send it to me.");
    let next = comment(&view, "And send it to me.");
    assert_eq!(next["thread"], json!("terminal-thread-worker-a"));
    let said = w.show_in_view("commander", "first")["recent"]["said"].clone();
    let said = said.as_array().unwrap();
    assert!(
        said.iter()
            .all(|row| row["thread"] != "terminal-thread-worker-a"
                || !row["done"].as_bool().unwrap_or(false))
    );
    assert!(!folds(&w, "terminal-thread-worker-a"));
}

#[test]
fn words_nothing_replied_to_stay_open_until_someone_answers_them() {
    let w = Workspace::new();
    start(&w);
    let path = w.directory.path().join("main.jsonl");
    write_log(
        &path,
        &[
            typed(
                "fixture-worker-a",
                "typed-1",
                1,
                "Look at the board.",
                false,
            ),
            reply("fixture-worker-a", "reply-1", 2, "The board is fine."),
            typed(
                "fixture-worker-a",
                "typed-2",
                3,
                "Look at the queue.",
                false,
            ),
        ],
    );
    import(&w, &path);
    let view = copied(&w, "Look at the queue.");
    let terminal = "terminal-thread-worker-a";
    assert!(!folds(&w, terminal));
    assert!(
        view["main_brief"]["instructions"]
            .as_array()
            .unwrap()
            .iter()
            .all(|row| row["thread"] != terminal),
        "words said in the terminal are not handed to main again"
    );
    assert!(
        view["owed_replies"]
            .as_array()
            .unwrap()
            .iter()
            .all(|row| row["thread"] != terminal),
        "no gate or reminder demands a web reply to terminal words"
    );
    let home = w.show()["home"]["requests"].to_string();
    assert!(!home.contains(terminal), "{home}");
    let copies = |body: &str| {
        let rows = view["comments"].as_array().unwrap();
        rows.iter().filter(|row| row["body"] == body).count()
    };
    assert_eq!(
        copies("The board is fine."),
        1,
        "a second pass adds nothing"
    );
    let open = comment(&view, "Look at the queue.")["id"].clone();
    w.apply(
        "late-answer",
        "worker-a",
        json!({"operation":"comment","thread":terminal,"body":"The queue is fine too.","in_reply_to":open}),
    );
    assert!(folds(&w, terminal));
    w.apply(
        "typed-on-the-page",
        "commander",
        json!({"operation":"comment","thread":terminal,"body":"Then clear it."}),
    );
    let view = w.show();
    for list in [&view["owed_replies"], &view["main_brief"]["instructions"]] {
        assert!(list.to_string().contains("typed-on-the-page"), "{view}");
    }
    assert!(!folds(&w, terminal));
    let later = typed("fixture-worker-a", "typed-3", 4, "And the board?", false);
    let next = w.directory.path().join("later.jsonl");
    write_log(&next, &[later]);
    import(&w, &next);
    let owed = copied(&w, "And the board?")["owed_replies"].to_string();
    assert!(owed.contains("typed-on-the-page"), "{owed}");
}

#[test]
fn a_web_reply_first_leaves_the_later_terminal_answer_read_and_the_conversation_done() {
    let w = Workspace::new();
    start(&w);
    let path = w.directory.path().join("main.jsonl");
    let asked = typed("fixture-worker-a", "typed-1", 1, "Check the queue.", false);
    write_log(&path, std::slice::from_ref(&asked));
    import(&w, &path);
    let terminal = "terminal-thread-worker-a";
    let source = comment(&copied(&w, "Check the queue."), "Check the queue.")["id"].clone();
    w.apply(
        "web-first",
        "worker-a",
        json!({"operation":"comment","thread":terminal,"body":"Looking now.","in_reply_to":source}),
    );
    write_log(
        &path,
        &[
            asked,
            reply("fixture-worker-a", "reply-1", 2, "The queue is empty."),
        ],
    );
    import(&w, &path);
    copied(&w, "The queue is empty.");
    assert!(folds(&w, terminal));
    let shown = w.show_in_view("commander", "first");
    let row = shown["recent"]["said"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["id"] == source)
        .unwrap();
    assert_eq!(row["answer"]["text"], json!("The queue is empty."));
    assert_eq!(row["answer"]["unseen"], json!(false));
}

#[test]
fn only_what_the_seat_holder_heard_since_taking_it_is_copied() {
    let w = Workspace::new();
    start(&w);
    let path = w.directory.path().join("main.jsonl");
    let mut earlier = typed(
        "fixture-worker-a",
        "typed-0",
        0,
        "Before it was main.",
        false,
    );
    earlier["timestamp"] = json!("2000-01-01T00:00:00.000Z");
    let during = typed(
        "fixture-worker-a",
        "typed-1",
        1,
        "While it was main.",
        false,
    );
    write_log(&path, &[earlier.clone(), during.clone()]);
    import(&w, &path);
    copied(&w, "While it was main.");
    w.apply("bind-b", "worker-b", binding(1, "worker-b"));
    let after = typed("fixture-worker-a", "typed-2", 2, "After it left.", false);
    write_log(&path, &[earlier, during, after]);
    import(&w, &path);
    let other = w.directory.path().join("next.jsonl");
    let next = typed("fixture-worker-b", "typed-b", 3, "To the next main.", false);
    write_log(&other, &[next]);
    import(&w, &other);
    let said = copied(&w, "To the next main.")["comments"].to_string();
    assert!(said.contains("While it was main."), "{said}");
    assert!(!said.contains("Before it was main."), "{said}");
    assert!(!said.contains("After it left."), "{said}");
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
        json!({"operation":"question","thread":id,"basis":thread(&w.show(), &id)["basis"],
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
