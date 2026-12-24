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
        let body = response.body_mut().read_to_vec().unwrap();
        let value = if body.is_empty() {
            Value::Null
        } else {
            serde_json::from_slice(&body).unwrap()
        };
        (status, etag, vary, value)
    };
    let threads = |value: &Value, list: &str| -> Vec<String> {
        value[list]
            .as_array()
            .unwrap()
            .iter()
            .map(|row| {
                row[if list == "threads" { "id" } else { "thread" }]
                    .as_str()
                    .unwrap()
                    .to_owned()
            })
            .collect()
    };
    let (status, goal_tag, vary, on_goal) = read(&goal, "none");
    assert_eq!(status, 200);
    assert_eq!(on_goal["scope"], goal.as_str());
    assert!(vary.contains("AC-Scope"), "{vary}");
    assert!(
        threads(&on_goal, "threads").contains(&task),
        "{:?}",
        threads(&on_goal, "threads")
    );
    assert!(!threads(&on_goal, "comments").contains(&other));
    assert!(on_goal.get("stats").is_none());
    let (status, other_tag, _, on_other) = read("other", "none");
    assert_eq!(status, 200);
    assert_eq!(on_other["scope"], "other");
    assert!(threads(&on_other, "comments").contains(&other));
    assert!(!threads(&on_other, "comments").contains(&task));
    assert_ne!(goal_tag, other_tag);
    assert_eq!(read("other", &goal_tag).0, 200);
    assert_eq!(read(&goal, &goal_tag).0, 304);
}

#[test]
fn an_open_conversation_keeps_what_was_read_of_every_message_it_holds() {
    let w = Workspace::new();
    let main = start(&w);
    let say = |id: &str, body: &str| {
        w.apply(
            id,
            "worker-a",
            json!({"operation":"comment","thread":main,"body":body}),
        );
    };
    for n in 0..4 {
        say(&format!("before-{n}"), "Read by the interpretation.");
    }
    w.apply(
        "frame",
        "worker-a",
        json!({"operation":"frame","thread":main,"basis":thread(&w,&main)["basis"],"title":"First use","summary":"An agent interpretation, not the user's original words.","next":"Observe the actual journey and repair its cause.","attention":"owner","links":[],"evidence":[]}),
    );
    for n in 0..3 {
        say(&format!("after-{n}"), &"x".repeat(40_000));
    }
    let after = w.show()["comments"].as_array().unwrap().last().unwrap()["sequence"].to_string();
    let (status, wire) = read_headers(
        &w,
        "commander",
        "state",
        &[
            ("ac-view", "board"),
            ("ac-refresh", "1"),
            ("ac-thread", &main),
            ("ac-after", &after),
        ],
    );
    assert_eq!(status, 200);
    let screen: Value = serde_json::from_slice(&wire).unwrap();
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

#[test]
fn a_refresh_is_answered_from_the_kept_view_and_only_a_reader_of_gzip_gets_gzip() {
    let w = Workspace::new();
    start(&w);
    let _held = w.hold_revision();
    let refresh = [("ac-view", "board"), ("ac-refresh", "1")];
    let gzip = [refresh[0], refresh[1], ("accept-encoding", "gzip")];
    let mut packed = with_headers(&w, "commander", "state", &gzip);
    assert_eq!(packed.headers()["content-encoding"], "gzip");
    let tag = packed.headers()["etag"].clone();
    let packed = packed.body_mut().read_to_vec().unwrap();
    let mut again = with_headers(&w, "commander", "state", &gzip);
    assert_eq!(again.headers()["etag"], tag);
    assert_eq!(again.body_mut().read_to_vec().unwrap(), packed);
}

#[test]
fn a_long_conversation_opens_with_its_newest_messages_up_to_one_mebibyte() {
    let w = Workspace::new();
    let thread = start(&w);
    for n in 0..30 {
        let body = format!("{n} {}", "x".repeat(40_000));
        let command = json!({"operation":"comment","thread":thread,"body":body});
        w.apply(&format!("long-{n:02}"), "worker-a", command);
    }
    let screen = super::cursor::screen_poll(&w, &thread, None, None);
    let held: Vec<usize> = screen["comments"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|row| row["preview"] != true)
        .filter_map(|row| row["id"].as_str()?.strip_prefix("long-")?.parse().ok())
        .collect();
    assert_eq!(screen["screen_pending"], true);
    assert!(
        (24..30).all(|n| held.contains(&n)),
        "newest first: {held:?}"
    );
    assert!(
        (0..5).all(|n| held.contains(&n)),
        "then the oldest: {held:?}"
    );
    assert!((25..=27).contains(&held.len()), "1 MiB: {held:?}");
}
