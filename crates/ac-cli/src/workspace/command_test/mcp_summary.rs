use super::super::super::super::delivery::{Overlord, pane, until};
use super::*;

#[test]
fn coordination_reads_are_current_scoped_and_skip_other_comments() {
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
    let other = w.apply(
        "other",
        "commander",
        json!({"operation":"discuss","target":{"kind":"main"},"body":"A separate matter","session":null}),
    )["result"]["thread"]
        .as_str()
        .unwrap()
        .to_owned();
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    let poisoned = db
        .execute(
            "UPDATE workspace_comments SET source='{}' WHERE thread=?1",
            [&other],
        )
        .unwrap();
    assert_eq!(poisoned, 1);
    let whole = Command::new(env!("CARGO_BIN_EXE_ac"))
        .args(["workspace", "show", &w.endpoint])
        .arg(w.credential("commander"))
        .output()
        .unwrap();
    assert!(!whole.status.success());
    w.apply(
        "limit",
        "commander",
        json!({"operation":"wip","limit":17,"reason":"Exercise a new journal revision"}),
    );
    w.apply(
        "later",
        "commander",
        json!({"operation":"comment","thread":main,"body":"A later note"}),
    );
    let status = read("status", json!({}));
    assert_eq!(status["wip"]["max_open_goals"], 17);
    assert_eq!(
        status["wip"]["open_goals"],
        status["open_goals"].as_array().unwrap().len()
    );
    assert!(
        read("evidence", json!({}))
            .to_string()
            .contains("A later note")
    );
    assert!(read("decisions", json!({})).is_array());
}

#[test]
fn a_missing_connected_thread_is_named_and_does_not_blame_the_controller() {
    let w = Workspace::new();
    start(&w);
    let other = w.apply(
        "other",
        "commander",
        json!({"operation":"discuss","target":{"kind":"main"},"body":"Soon gone","session":null}),
    )["result"]["thread"]
        .as_str()
        .unwrap()
        .to_owned();
    let path = w.directory.path().join("gone.token");
    let server = serve(&w, &path, &other, "read");
    let token = fs::read_to_string(path).unwrap();
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    let gone = db
        .execute("DELETE FROM workspace_threads WHERE id=?1", [&other])
        .unwrap();
    assert_eq!(gone, 1);
    for name in ["status", "evidence", "decisions"] {
        let (failed, text) = call(&server.url, &token, name, json!({}));
        assert!(failed, "{name}: {text}");
        assert_eq!(text, "Connected thread unavailable", "{name}");
    }
}

#[test]
fn the_short_status_says_why_a_task_made_here_is_held_or_stopped() {
    let mut w = Workspace::new();
    w.stop();
    let asking = pane(
        "%1",
        "codex",
        "fixture-worker-a",
        "working",
        json!({"pending_questions":1}),
    );
    let _stand = Overlord::start(&w, vec![asking]);
    w.start();
    let main = start(&w);
    let (_, task) = create_work(&w, &main);
    let path = w.directory.path().join("stops.token");
    let server = serve(&w, &path, &main, "read");
    let token = fs::read_to_string(path).unwrap();
    let why = |args: Value| {
        let (failed, body) = call(&server.url, &token, "status", args);
        assert!(!failed, "{body}");
        let status: Value = serde_json::from_str(&body).unwrap();
        let made = status["thread"]["derived"].as_array().unwrap();
        let row = made.iter().find(|d| d["task"] == task).unwrap();
        row["why"].clone()
    };
    let hold = |seconds: u64, reason: &str| {
        let hold = json!({"operation":"hold","thread":task,"seconds":seconds,"reason":reason});
        w.apply(&format!("hold-{seconds}"), "commander", hold);
    };
    hold(600, "Wait for the gate");
    assert_eq!(why(json!({})), "Wait for the gate · commander");
    let home = w.show()["home"]["blocked"][0].clone();
    assert_eq!(home["task"], task);
    assert_eq!(home["state"], "on_hold");
    assert_eq!(home["reason"], "Wait for the gate · commander");
    assert_eq!(why(json!({"board":"full"})), why(json!({})));
    hold(0, "Gate passed");
    let take = json!({"operation":"take","task":task,"expected":w.basis()});
    w.apply("pick", "worker-a", take);
    let note = json!({"operation":"comment","thread":task,"body":"How far is it?"});
    w.apply("note", "commander", note);
    until("the open question", || {
        (why(json!({"board":"full"})) == "its terminal has a question open").then_some(())
    });
    assert_eq!(why(json!({})), "its terminal has a question open");
}
