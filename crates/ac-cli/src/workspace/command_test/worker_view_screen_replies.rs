use super::*;

#[test]
fn a_closed_preview_keeps_which_text_each_reply_answers() {
    let w = Workspace::new();
    let thread = start(&w);
    let say = |key: &str, actor: &str, more: Value| {
        let mut command = json!({"operation":"comment","thread":thread,"body":key});
        command
            .as_object_mut()
            .unwrap()
            .extend(more.as_object().unwrap().clone());
        w.apply(key, actor, command);
    };
    say("plain", "worker-a", json!({}));
    let digest = w.show()["comments"][0]["source"]["snapshot"].clone();
    say(
        "exact",
        "worker-a",
        json!({"in_reply_to":"intent","reply_digest":digest}),
    );
    let headers = [("ac-view", "board"), ("ac-refresh", "1")];
    let screen: Value =
        serde_json::from_slice(&read_headers(&w, "commander", "state", &headers).1).unwrap();
    let view = w.show();
    let full = |id: &Value| {
        let mut rows = view["comments"].as_array().unwrap().iter();
        rows.find(|row| row["id"] == *id).unwrap().clone()
    };
    for row in screen["comments"].as_array().unwrap() {
        assert_eq!(row["preview"], true);
        for field in ["in_reply_to", "reply_digest", "responder_comment"] {
            let whole = full(&row["id"]);
            assert_eq!(row[field], whole[field], "{field} of {}", row["id"]);
        }
    }
    let exact = full(&json!("exact"));
    assert_eq!(
        (&exact["in_reply_to"], &exact["reply_digest"]),
        (&json!("intent"), &digest)
    );
    assert_eq!(full(&json!("plain"))["responder_comment"], true);
}

#[test]
fn a_closed_preview_shows_that_the_commander_wrote_more_than_once() {
    let w = Workspace::new();
    start(&w);
    // The opening pair and closing pair come from sessions, with both requests between them.
    w.apply("own", "worker-a", json!({"operation":"discuss","target":{"kind":"main"},"body":"Opened by a session.","session":null}));
    let thread = "ws-own-thread";
    let say = |key: &str, actor: &str| {
        w.apply(
            key,
            actor,
            json!({"operation":"comment","thread":thread,"body":key}),
        );
    };
    say("n1", "worker-a");
    say("first-request", "commander");
    say("second-request", "commander");
    say("n2", "worker-a");
    say("n3", "worker-a");
    let headers = [("ac-view", "board"), ("ac-refresh", "1")];
    let screen: Value =
        serde_json::from_slice(&read_headers(&w, "commander", "state", &headers).1).unwrap();
    let requests = screen["comments"].as_array().unwrap().iter();
    let requests = requests.filter(|row| row["thread"] == thread && row["actor"] == "commander");
    assert_eq!(
        requests.count(),
        2,
        "one visible request would claim every later note"
    );
}
