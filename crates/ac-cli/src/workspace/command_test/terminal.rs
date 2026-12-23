use super::{Workspace, conversation::start};
use serde_json::{Value, json};
use std::time::{Duration, Instant};

#[test]
fn terminals_list_every_overlord_host_and_a_silent_one_holds_back_no_other() {
    use super::delivery::{Overlord, pane};
    let mut w = Workspace::empty();
    let address =
        |w: &Workspace| std::fs::read_to_string(w.directory.path().join("overlord")).unwrap();
    let _far = Overlord::start(&w, vec![pane("%1", "claude", "there", "idle", json!({}))]);
    let far = address(&w);
    let stand = Overlord::start(&w, vec![pane("%1", "codex", "here", "idle", json!({}))]);
    w.start();
    // Two peers that accept the connection and never answer: each costs its own timeout.
    let silent: Vec<_> = (0..2).map(|_| Overlord::unreachable(vec![])).collect();
    let mut peers = vec![
        json!({"name":"fixture","url":"http://127.0.0.1:9"}),
        json!({"name":"far","url":far}),
        json!({"name":"far","url":far}),
        json!({"name":"conflict","url":far}),
        json!({"name":"conflict","url":"http://127.0.0.1:9"}),
        json!({"name":"conflict","url":far}),
    ];
    peers.extend(
        silent
            .iter()
            .enumerate()
            .map(|(i, (_, url, _))| json!({"name":format!("silent{i}"),"url":url})),
    );
    stand.set_peers(peers);
    let commander = std::fs::read_to_string(w.credential("commander")).unwrap();
    let begun = Instant::now();
    let answer: Value = ureq::get(format!("{}/api/sidebar", w.endpoint))
        .header("Authorization", format!("Bearer {commander}"))
        .call()
        .unwrap()
        .body_mut()
        .read_json()
        .unwrap();
    let took = begun.elapsed();
    let hosts = answer["hosts"].as_array().unwrap();
    let names: Vec<_> = hosts.iter().map(|h| h["name"].as_str().unwrap()).collect();
    assert_eq!(
        names,
        ["fixture", "far", "silent0", "silent1"],
        "own host first, itself never twice"
    );
    for (host, agent) in [(&hosts[0], "codex"), (&hosts[1], "claude")] {
        assert_eq!(host["sessions"][0]["pane"], "%1", "{answer}");
        assert_eq!(host["sessions"][0]["agent"], agent, "{answer}");
    }
    assert_eq!(hosts[2]["sessions"], Value::Null, "unknown, not empty");
    assert_eq!(hosts[3]["sessions"], Value::Null, "unknown, not empty");
    assert!(
        took < Duration::from_millis(3500),
        "silent hosts are read side by side: {took:?}"
    );
    for (listener, _, _) in &silent {
        let (mut peer, _) = listener.accept().unwrap();
        let (head, _) = super::delivery::whole_request(&mut peer).unwrap();
        assert!(head.starts_with("get /api/sessions?watcher=1 "), "{head}");
        assert!(
            !head.contains("authorization") && !head.contains(commander.trim()),
            "{head}"
        );
    }
}

fn row(uuid: &str, second: u8, text: &str, automated: bool) -> Value {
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
        "uuid": uuid, "timestamp": format!("2026-12-08T00:00:{second:02}.000Z"),
        "userType": "external", "entrypoint": "cli", "cwd": "/work/project",
        "sessionId": "fixture-worker-a", "version": "2.1.337", "gitBranch": "main"
    })
}

#[test]
fn only_the_commander_sees_the_persons_terminal_words_to_every_main_that_held() {
    let w = Workspace::new();
    start(&w);
    let log = w.directory.path().join("main.jsonl");
    let rows = [
        row("typed-1", 1, "Open the recent work.", false),
        row("notice", 2, "A task finished.", true),
        row("typed-2", 3, "And the second thing.", false),
    ];
    std::fs::write(
        &log,
        rows.iter().map(|r| format!("{r}\n")).collect::<String>(),
    )
    .unwrap();
    let imported = std::process::Command::new(env!("CARGO_BIN_EXE_ac"))
        .args(["conversations", "import", "claude"])
        .arg(&w.store)
        .arg(&log)
        .output()
        .unwrap();
    assert!(
        imported.status.success(),
        "{}",
        String::from_utf8_lossy(&imported.stderr)
    );

    let shown = w.show()["terminal"].clone();
    let texts: Vec<_> = shown["statements"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["text"].as_str().unwrap())
        .collect();
    assert_eq!(texts, ["Open the recent work.", "And the second thing."]);
    assert_eq!(shown["statements"][0]["session"], "worker-a");
    assert_eq!(shown["statements"][0]["event"], "typed-1");
    assert_eq!(shown["read_through"], "2026-12-08T00:00:03.000Z");
    assert_eq!(shown["unread"], json!([]));
    assert_eq!(shown["statements"][0]["outcomes"], json!([]));
    assert!(w.show_as("worker-a").get("terminal").is_none());
    assert!(w.show_as("worker-b").get("terminal").is_none());
}
