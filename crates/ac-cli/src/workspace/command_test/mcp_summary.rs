use super::*;

#[test]
fn coordination_reads_are_current_scoped_and_within_one_second_at_p95() {
    let w = Workspace::new();
    let main = start(&w);
    create_work(&w, &main);
    let path = w.directory.path().join("summary.token");
    let server = serve(&w, &path, &main, "write");
    let token = fs::read_to_string(path).unwrap();
    let read = |name: &str, args: Value| {
        let (failed, body) = call(&server.url, &token, name, args);
        assert!(!failed, "{body}");
        serde_json::from_str::<Value>(&body).unwrap()
    };
    let before = read("status", json!({}));
    assert_eq!(before["recent_proposals"], json!([]));
    let (failed, body) = call(
        &server.url,
        &token,
        "propose_goal",
        json!({"key":"one","title":"Private goal","intent":"Private details"}),
    );
    assert!(!failed, "{body}");
    let after = read("status", json!({}));
    assert_eq!(after["recent_proposals"][0]["title"], "Private goal");
    assert!(!after.to_string().contains("Private details"));
    assert_eq!(after["open_goals"][0]["title"], "First use works");
    assert_eq!(
        after["thread"],
        read("status", json!({"board":"full"}))["thread"]
    );
    let path = w.directory.path().join("second.token");
    let mut other = entry(&w, "127.0.0.1:0", &path, "worker-b", &main, "read");
    other.env("AC_MCP_CONVERSATION", "another/chat");
    let dedicated = launch(other);
    let (failed, text) = call(
        &dedicated.url,
        &fs::read_to_string(path).unwrap(),
        "status",
        json!({}),
    );
    assert!(!failed && !text.contains("Private goal"), "{text}");
    let summary: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(
        summary["recent_proposals"][0]["id"],
        after["recent_proposals"][0]["id"]
    );
    // Sequence order breaks timestamp ties at the five-proposal boundary.
    for i in 2..=6 {
        let (failed, body) = call(
            &server.url,
            &token,
            "propose_goal",
            json!({"key":format!("goal-{i}"),"title":format!("Goal {i}"),"intent":"Review"}),
        );
        assert!(!failed, "{body}");
        if i >= 5 {
            let result = read("status", json!({}));
            let recent = result["recent_proposals"].as_array().unwrap();
            assert_eq!(recent.len(), 5);
            assert_eq!(recent[0]["title"], format!("Goal {i}"));
            assert_eq!(
                recent[4]["title"],
                if i == 5 { "Private goal" } else { "Goal 2" }
            );
        }
    }
    let state = w.show();
    let expected: Vec<_> = state["comments"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| c["thread"] == main)
        .collect();
    assert_eq!(read("evidence", json!({})), json!(expected));
    for name in ["status", "evidence", "decisions"] {
        let mut samples = vec![];
        for i in 0..20 {
            let limit = 10 + i;
            if i % 4 == 0 {
                w.apply(&format!("limit-{name}-{i}"),"commander",json!({"operation":"wip","limit":limit,"reason":"Exercise a new journal revision"}));
            }
            let start = Instant::now();
            let result = read(name, json!({}));
            samples.push(start.elapsed());
            if name == "status" {
                assert_eq!(result["wip"]["max_open_goals"], 10 + i / 4 * 4);
                assert_eq!(
                    result["wip"]["open_goals"],
                    result["open_goals"].as_array().unwrap().len()
                );
            } else {
                assert!(result.is_array())
            }
        }
        samples.sort();
        assert!(
            samples[18] <= Duration::from_secs(1),
            "{name} p95 {:?} exceeds one second",
            samples[18]
        );
    }
}
