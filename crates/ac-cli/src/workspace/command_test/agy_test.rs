use super::*;
use crate::seat_tick_test::discovery;

#[test]
fn agy_peer_registers_only_the_live_acp_child_and_releases_after_eof() {
    let w = controller(&["fixture"], &["second"]);
    let peer = Peer::new(&w);
    peer.capacity.set("1");
    discovery::install(&peer.root, &peer.stand, "agy");
    fs::rename(peer.root.join(".gemini"), peer.root.join("home/.gemini")).unwrap();
    let tree = peer.slot().join("tree");
    let shell = pane(
        "%5",
        "shell",
        "",
        "running",
        json!({"pid":77,"started":5,"cwd":tree}),
    );
    peer.stand.set(vec![shell.clone()]);
    switch(&w, "on", true, &[], 0);
    let first = peer.step(&w);
    assert_eq!(first["reserve"]["agent"], "agy", "{first}");
    let name = first["reserve"]["name"].as_str().unwrap();
    let key = peer.store.join(format!("credentials/{name}.key"));
    let files = tree.join(".worker/.ac");
    let (child, live) = discovery::start_agy(&peer.root, name);
    let typed = peer.stand.posts(200).len();
    let mut changed = live.clone();
    changed["session_id"] = json!("another");
    let mut replaced = live.clone();
    replaced["pid"] = json!(2);
    let mut pending = live.clone();
    pending["pending_questions"] = json!(1);
    for panes in [
        vec![pending],
        vec![changed],
        vec![replaced],
        vec![live.clone(), live.clone()],
    ] {
        peer.stand.set(panes);
        let tick: Value = serde_json::from_slice(&peer.tick(&w).stdout).unwrap();
        assert!(
            matches!(tick["workers"][0]["act"].as_str(), Some("wait" | "look")),
            "{tick}"
        );
        assert!(!key.exists() && !w.credential(name).exists());
    }
    peer.stand.set(vec![live.clone()]);
    switch(&w, "skip", true, &["agy"], 1);
    let refused: Value = serde_json::from_slice(&peer.tick(&w).stdout).unwrap();
    assert_eq!(refused["workers"][0]["act"], "look", "{refused}");
    assert!(!key.exists() && !files.join("exit").exists());
    switch(&w, "resume", true, &[], 2);
    let change = peer.root.join("replace-child");
    fs::write(&change, "").unwrap();
    let interrupted: Value = serde_json::from_slice(&peer.tick(&w).stdout).unwrap();
    assert!(
        interrupted["says"]
            .as_str()
            .unwrap()
            .contains("Lost agy launch"),
        "{interrupted}"
    );
    assert!(!key.exists() && !tree.join(".worker/seen").exists());
    fs::remove_file(change).unwrap();
    fs::write(files.join("agent"), live["pid"].to_string()).unwrap();
    let mut missing = live.clone();
    missing["session_id"] = Value::Null;
    peer.stand.set(vec![missing]);
    let registration = peer.follow(&w);
    assert_eq!(registration["act"], "register", "{registration}");
    assert_eq!(observed(&w, name, TASK)["provider_session"], "acp-session");
    assert_eq!(thread(&w.show(), TASK)["session"], name);
    assert_eq!(
        fs::read(&key).unwrap(),
        fs::read(w.credential(name)).unwrap()
    );
    peer.stand.set(vec![]);
    assert_eq!(peer.follow(&w)["act"], "wait");
    peer.stand.set(vec![live]);
    discovery::report_agy(&w, name, &tree);
    assert_eq!(peer.follow(&w)["act"], "wait");
    assert_eq!(peer.stand.posts(200).len(), typed);
    fs::write(files.join("done"), "").unwrap();
    assert!(child.wait_with_output().unwrap().status.success());
    peer.stand.set(vec![]);
    fs::write(peer.store.join("network-hold"), "").unwrap();
    let released = peer.step(&w);
    assert_eq!(released["workers"][0]["act"], "release", "{released}");
    assert!(!key.exists());
    fs::remove_file(peer.store.join("network-hold")).unwrap();
    peer.stand.set(vec![shell]);
    let next = peer.step(&w);
    assert_eq!(next["reserve"]["task"], SECOND, "{next}");
}
