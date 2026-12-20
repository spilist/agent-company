use super::*;

#[test]
fn the_screen_returns_every_new_message_in_a_large_delta() {
    let w = Workspace::new();
    let thread = start(&w);
    let board = [("ac-view", "board")];
    let (_, full) = read_headers(&w, "commander", "state", &board);
    let full: Value = serde_json::from_slice(&full).unwrap();
    let cursor = full["comment_cursors"][&thread]
        .as_str()
        .unwrap()
        .to_owned();
    for (key, body) in [
        ("large-a", "short A".to_owned()),
        ("large-b", "b".repeat(40_000)),
        ("large-c", "c".repeat(40_000)),
        ("large-d", "short D".to_owned()),
    ] {
        w.apply(
            key,
            "worker-a",
            json!({"operation":"comment","thread":thread,"body":body}),
        );
    }
    let (status, wire) = read_headers(
        &w,
        "commander",
        "state",
        &[
            ("ac-view", "board"),
            ("ac-refresh", "1"),
            ("ac-thread", &thread),
            ("ac-after", &cursor),
            ("ac-after-amendment", "0"),
        ],
    );
    assert_eq!(status, 200);
    let screen: Value = serde_json::from_slice(&wire).unwrap();
    let comments = screen["comments"].as_array().unwrap();
    let by_id = |id: &str| comments.iter().find(|row| row["id"] == id).unwrap();
    assert_eq!(by_id("large-a")["body"], "short A");
    assert_eq!(by_id("large-d")["body"], "short D");
    for id in ["large-b", "large-c"] {
        let body = by_id(id)["body"].as_str().unwrap();
        assert_eq!(body.chars().count(), 513);
        assert!(body.ends_with('…'));
    }
    assert_eq!(
        screen["comment_cursors"][&thread],
        by_id("large-d")["sequence"].as_i64().unwrap().to_string()
    );
}

#[test]
fn the_screen_refresh_keeps_frame_currency_after_a_linked_cancellation() {
    let w = Workspace::new();
    let main = start(&w);
    let (_, task) = create_work(&w, &main);
    w.apply(
        "frame",
        "worker-a",
        json!({"operation":"frame","thread":main,"basis":thread(&w,&main)["basis"],"title":"First use","summary":"An agent interpretation, not the user's original words.","next":"Observe the actual journey and repair its cause.","attention":"owner","links":[],"evidence":[]}),
    );
    assert_eq!(thread(&w, &main)["interpretation"]["current"], true);
    w.apply(
        "cancel-task",
        "commander",
        json!({"operation":"cancel","task":task,"expected":thread(&w,&task)["basis"]["task"]["expected"],"reason":"No longer needed."}),
    );
    let (status, wire) = read_headers(
        &w,
        "commander",
        "state",
        &[("ac-view", "board"), ("ac-refresh", "1")],
    );
    assert_eq!(status, 200);
    let screen: Value = serde_json::from_slice(&wire).unwrap();
    let row = screen["threads"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["id"] == main)
        .unwrap();
    assert_eq!(row["interpretation"]["current"], false);
}

#[test]
fn the_screen_refresh_invalidates_a_partition_when_its_source_is_amended() {
    let w = Workspace::new();
    let main = start(&w);
    let view = w.show();
    let message = view["comments"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["id"] == "intent")
        .unwrap();
    let length = message["body"].as_str().unwrap().len();
    w.apply(
        "claim",
        "worker-a",
        json!({"operation":"partition","thread":main,"source":"intent","digest":message["source"]["snapshot"],"previous":null,"spans":[{"start":0,"end":length,"kind":"unknown","reference":null,"reason":null}]}),
    );
    let read = || {
        let (status, wire) = read_headers(
            &w,
            "commander",
            "state",
            &[("ac-view", "board"), ("ac-refresh", "1")],
        );
        assert_eq!(status, 200);
        serde_json::from_slice::<Value>(&wire).unwrap()
    };
    assert_eq!(read()["message_partitions"][0]["current"], true);
    w.apply(
        "amend-intent",
        "commander",
        json!({"operation":"amend","thread":main,"comment":"intent","body":"A corrected input"}),
    );
    assert_eq!(read()["message_partitions"][0]["current"], false);
}
