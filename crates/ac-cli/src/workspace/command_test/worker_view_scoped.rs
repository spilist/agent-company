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
