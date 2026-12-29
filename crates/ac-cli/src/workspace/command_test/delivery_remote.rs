use super::*;

#[test]
fn a_message_to_a_remote_worker_waits_while_its_host_is_down_and_arrives_once_on_reconnect() {
    let remote_pane = |more: Value| pane("%1", "codex", OWN, "idle", more);
    let local_stranger = vec![pane("%7", "codex", "thread-b", "idle", json!({}))];
    let (mut w, stand, thread) = started(local_stranger.clone());
    let (listener, remote_base, remote) = Overlord::unreachable(vec![remote_pane(json!({}))]);
    let peer = |name: &str| stand.set_peers(vec![json!({"name":name,"url":remote_base})]);
    let busy = |id: &str, state: &str, approximate: bool| {
        let more = json!({"state_approx":approximate});
        remote.set(vec![pane(id, "codex", OWN, state, more)]);
    };
    let detail = |expected: &str| wait_receiver(&w, "worker-a", "busy", Some(expected));
    peer("build_node-1");
    let down = receiver(&w, "unanswered");
    let problem = down["detail"].as_str().unwrap();
    assert!(problem.contains("build_node-1"), "{down}");
    let check_attempts = |w: &Workspace, count: usize| {
        let view = w.show();
        let attempts = view["delivery"]["attempts"].as_array().unwrap();
        assert_eq!(attempts.len(), count);
        let sent = remote.posts(200);
        assert_eq!(sent.len(), count, "one remote post per message");
        assert!(stand.posts(200).is_empty(), "nothing typed locally");
    };
    check_attempts(&w, 0);

    busy("%1", "working", false);
    Overlord::run(listener, remote.clone());
    let located = "working · Overlord build_node-1 %1";
    detail(located);
    busy("%1", "working", true);
    assert_eq!(receiver(&w, "approximate")["detail"], "");
    busy("%1", "working", false);
    detail(located);

    // Wait for a distinct observation between cases so stale detail cannot pass.
    peer("build.example");
    detail("working");
    peer("build_node-1");
    detail(located);
    busy("%1 sample text", "working", false);
    detail("working");
    busy("%1", "https://example.test", false);
    detail("Overlord build_node-1 %1");
    busy("%1", "needs_you", false);
    detail("needs_you · Overlord build_node-1 %1");
    peer("build east");
    detail("needs_you");
    let listed = |url: &str| json!({"name": "build east", "url": url});
    stand.set_peers(vec![listed(&remote_base), listed(" ")]);
    let conflict = "overlord roster: incomplete peer list";
    wait_receiver(&w, "worker-a", "unanswered", Some(conflict));
    check_attempts(&w, 0);
    peer("build east");
    remote.set(vec![remote_pane(json!({}))]);
    let first = remote.post(200, 0);
    let id = first["id"].as_str().unwrap();
    assert_eq!(first["pane"], "%1");
    assert_eq!(first["expect_session_id"], OWN);
    let view = w.show();
    let attempt = &view["delivery"]["attempts"][0];
    assert_eq!(attempt["id"], id);
    assert_eq!(attempt["host"], "build east", "recorded remote host");
    assert!(attempt["seen_at"].is_null());
    assert_eq!(stand.posts(200).len(), 0, "nothing typed locally");

    // The remote shows the id: seen.
    remote.set(vec![remote_pane(
        json!({"latest_request":format!("Agent Company delivery {id}")}),
    )]);
    until("the remote text seen", || seen(&w, 0).then_some(()));

    // The same provider session on both hosts reads ambiguous and gets no post.
    let mut both = local_stranger.clone();
    both.push(remote_pane(json!({})));
    stand.set(both);
    say(&w, "commander", &thread, "later");
    assert_eq!(receiver(&w, "ambiguous")["detail"], "");
    // A read of the remote follows the local one on each pass.
    remote.rounds();
    check_attempts(&w, 1);

    // Clear the local holder: the pending message arrives once on the remote,
    // and a restart types nothing again.
    stand.set(local_stranger);
    let second = remote.post(200, 1);
    assert_ne!(second["id"].as_str().unwrap(), id);
    assert_eq!(w.show()["delivery"]["attempts"][1]["host"], "build east");
    w.stop();
    w.start();
    remote.rounds();
    check_attempts(&w, 2);
}
