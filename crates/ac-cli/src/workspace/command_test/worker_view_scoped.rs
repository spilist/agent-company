use super::*;

#[test]
fn a_scoped_board_read_carries_that_board_alone_under_its_own_tag() {
    let w = Workspace::new();
    let main = start(&w);
    let (mission, task) = create_work(&w, &main);
    let other = w.apply("other", "commander", json!({"operation":"discuss","target":{"kind":"main"},"body":"A separate matter","session":null}))["result"]["thread"].as_str().unwrap().to_owned();
    let goal = format!("mission:{mission}");
    let _held = w.hold_revision();
    let read = |scope: &str, tag: &str| {
        let mut response = with_headers(
            &w,
            "commander",
            "state",
            &[
                ("ac-view", "board"),
                ("ac-refresh", "1"),
                ("ac-scope", scope),
                ("if-none-match", tag),
            ],
        );
        let status = response.status().as_u16();
        let etag = response.headers()["etag"].to_str().unwrap().to_owned();
        let vary = response.headers()["vary"].to_str().unwrap().to_owned();
        let value: Value = response.body_mut().read_json().unwrap_or_default();
        (status, etag, vary, value)
    };
    let holds = |value: &Value, list: &str, key: &str, id: &str| {
        let rows = value[list].as_array().unwrap();
        rows.iter().any(|row| row[key] == id)
    };
    let (status, goal_tag, vary, on_goal) = read(&goal, "none");
    assert_eq!(status, 200);
    assert_eq!(on_goal["scope"], goal.as_str());
    assert!(vary.contains("AC-Scope"), "{vary}");
    assert!(holds(&on_goal, "threads", "id", &task));
    assert!(!holds(&on_goal, "comments", "thread", &other));
    assert!(on_goal.get("stats").is_none());
    let (status, other_tag, _, on_other) = read("other", "none");
    assert_eq!(status, 200);
    assert_eq!(on_other["scope"], "other");
    assert!(holds(&on_other, "comments", "thread", &other));
    assert!(!holds(&on_other, "comments", "thread", &task));
    assert_ne!(goal_tag, other_tag);
    assert_eq!(read("other", &goal_tag).0, 200);
    assert_eq!(read(&goal, &goal_tag).0, 304);
}

#[test]
fn an_open_conversation_keeps_what_was_read_and_whether_its_frame_is_current() {
    let w = Workspace::new();
    let main = start(&w);
    let say = |id: &str, body: &str| {
        w.apply(
            id,
            "worker-a",
            json!({"operation":"comment","thread":main,"body":body}),
        );
    };
    let (_, task) = create_work(&w, &main);
    for n in 0..4 {
        say(&format!("before-{n}"), "Read by the interpretation.");
    }
    w.apply("frame", "worker-a", frame(&w, &main));
    let current = || {
        let view = board(&w, &[REFRESH]);
        let rows = view["threads"].as_array().unwrap().iter();
        let mut rows = rows.filter(|row| row["id"] == main);
        rows.next().unwrap()["interpretation"]["current"].clone()
    };
    assert_eq!(current(), true);
    w.apply(
        "cancel-task",
        "commander",
        json!({"operation":"cancel","task":task,"expected":thread(&w,&task)["basis"]["task"]["expected"],"reason":"No longer needed."}),
    );
    assert_eq!(current(), false);
    for n in 0..3 {
        say(&format!("after-{n}"), &"x".repeat(40_000));
    }
    let after = w.show()["comments"].as_array().unwrap().last().unwrap()["sequence"].to_string();
    let screen = board(&w, &[REFRESH, ("ac-thread", &main), ("ac-after", &after)]);
    let whole = w.show();
    let marked = |mark: &str| -> Vec<Value> {
        let rows = whole["comments"].as_array().unwrap().iter();
        rows.filter(|row| row["thread"] == main && row["mark"] == mark)
            .map(|row| row["id"].clone())
            .collect()
    };
    assert_eq!(marked("recent").len(), 3);
    let rows = screen["comments"].as_array().unwrap();
    let sent = rows.iter().find(|row| row["id"] == "after-2").unwrap();
    assert_eq!(sent["mark"], "recent");
    assert_eq!(screen["message_state"]["recent"], json!(marked("recent")));
    assert_eq!(
        screen["message_state"]["uncovered"],
        json!(marked("uncovered"))
    );
}

#[test]
fn a_board_read_with_any_other_parameter_is_built_in_its_turn_like_the_plain_one() {
    let w = Workspace::new();
    start(&w);
    let read = |route: &str, headers: &[(&str, &str)]| {
        let (status, body) = read_headers(&w, "commander", route, headers);
        let text = String::from_utf8_lossy(&body);
        assert_eq!(status, 200, "{route} {headers:?} {text}");
        serde_json::from_slice::<Value>(&body).unwrap()["threads"].clone()
    };
    for headers in [
        &[("ac-view", "board"), ("ac-refresh", "1")][..],
        &[("ac-view", "board")],
        &[("ac-view", "first")],
    ] {
        let plain = read("state", headers);
        for route in ["state?status=x", "state?unknown=1"] {
            assert_eq!(read(route, headers), plain, "{route}");
        }
    }
    let retired = read_headers(&w, "commander", "state", &[("ac-view", "stats")]);
    assert_eq!(retired.0, 410);
}
