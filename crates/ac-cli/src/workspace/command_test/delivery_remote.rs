use super::*;

#[test]
fn a_message_to_a_remote_worker_waits_while_its_host_is_down_and_arrives_once_on_reconnect() {
    let remote_pane = |more: Value| pane("%1", "codex", OWN, "idle", more);
    let local_stranger = vec![pane("%7", "codex", "thread-b", "idle", json!({}))];
    let (mut w, stand, thread) = started(local_stranger.clone());
    let (listener, remote_base, remote) = Overlord::unreachable(vec![remote_pane(json!({}))]);
    let peer = |name: &str| stand.set_peers(vec![json!({"name":name,"url":remote_base})]);
    let busy = |id: &str, state: &str, approximate: bool| {
        remote.set(vec![pane(
            id,
            "codex",
            OWN,
            state,
            json!({"state_approx":approximate}),
        )]);
    };
    let detail = |expected: &str| {
        until(expected, || {
            (receiver(&w, "busy")["detail"] == expected).then_some(())
        });
    };
    peer("build_node-1");
    let down = receiver(&w, "unanswered");
    assert!(
        down["detail"].as_str().unwrap().contains("build_node-1"),
        "{down}"
    );
    assert_eq!(w.show()["delivery"]["attempts"], json!([]));
    assert!(stand.posts(200).is_empty());
    assert!(remote.posts(200).is_empty());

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
    assert!(remote.posts(200).is_empty());
    assert_eq!(w.show()["delivery"]["attempts"], json!([]));

    remote.set(vec![remote_pane(json!({}))]);
    let first = remote.post(200, 0);
    let id = first["id"].as_str().unwrap();
    assert_eq!(first["pane"], "%1");
    assert_eq!(first["expect_session_id"], OWN);
    let view = w.show();
    let attempt = &view["delivery"]["attempts"][0];
    assert_eq!(attempt["id"], id);
    assert_eq!(
        attempt["host"], "build east",
        "the record names the remote host"
    );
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
    remote.rounds();
    stand.rounds();
    assert_eq!(remote.posts(200).len(), 1, "ambiguous sends nothing");
    assert_eq!(stand.posts(200).len(), 0, "ambiguous sends nothing");
    assert_eq!(
        w.show()["delivery"]["attempts"].as_array().unwrap().len(),
        1
    );

    // Clear the local holder: the pending message arrives once on the remote,
    // and a restart types nothing again.
    stand.set(local_stranger);
    let second = remote.post(200, 1);
    assert_ne!(second["id"].as_str().unwrap(), id);
    assert_eq!(w.show()["delivery"]["attempts"][1]["host"], "build east");
    w.stop();
    w.start();
    remote.rounds();
    assert_eq!(
        remote.posts(200).len(),
        2,
        "one post per message, no duplicate"
    );
    assert_eq!(stand.posts(200).len(), 0);
    assert_eq!(
        w.show()["delivery"]["attempts"].as_array().unwrap().len(),
        2
    );
}
