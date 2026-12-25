use super::*;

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
