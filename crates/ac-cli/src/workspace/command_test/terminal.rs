use super::Workspace;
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

#[path = "one_thread_test.rs"]
mod one_thread_test;
