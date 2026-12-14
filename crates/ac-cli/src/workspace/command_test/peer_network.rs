//! Change the peer restriction after the controller has committed a reply.
use super::*;

pub(super) fn command(peer: &Peer, w: &Workspace) -> Vec<String> {
    let mut command = host_command(w, "fixture");
    if peer.root.join("change-path").exists() {
        command.splice(0..0, [
            "/bin/sh".into(), "-c".into(), r#""$@" && : > "$0""#.into(),
            peer.store.join("network-hold").display().to_string(),
        ]);
    }
    command
}

#[test]
fn restriction_during_reserve_and_replay_then_one_start() {
    let w = controller(&["fixture", "other"], &["second"]);
    let peer = Peer::new(&w);
    peer.stand.set(vec![peer.shell()]);
    switch(&w, "on", true, &[], 0);
    fs::create_dir_all(&peer.store).unwrap();
    let hold = peer.store.join("network-hold");
    let change = peer.root.join("change-path");
    let reservation = || ledger(&w).into_iter().find(|row| row.1 == "fixture").unwrap();
    fs::write(&hold, "").unwrap();
    let blocked = peer.step(&w);
    assert_eq!(blocked["act"], "network_hold", "{blocked}");
    assert_eq!(blocked["reserve"]["reason"], "manual");
    assert!(blocked["reserve"]["resume"].is_string());
    assert_eq!(answer(&w, "other", reserve("other"))["task"], TASK);
    fs::write(&change, "").unwrap();
    for _ in 0..2 {
        fs::remove_file(&hold).unwrap();
        let tick = peer.step(&w);
        assert_eq!(tick["act"], "network_hold", "{tick}");
        assert!(peer.stand.posts(201).is_empty());
        assert!(peer.stand.posts(200).is_empty());
        assert!(!peer.slot().join("tree").exists());
        assert_eq!(ledger(&w).len(), 2);
        assert_eq!(reservation().2, "reserved");
    }
    let name = reservation().0;
    fs::remove_file(&change).unwrap();
    fs::remove_file(&hold).unwrap();
    let started = peer.step(&w);
    assert_eq!(started["act"], "started", "{started}");
    assert_eq!(started["reserve"]["name"], name);
    assert_eq!(peer.step(&w)["act"], "following");
    assert_eq!(peer.stand.posts(201).len(), 1);

    let files = peer.slot().join("tree/.worker/.ac");
    fs::write(files.join("agent"), "123").unwrap();
    peer.stand.set(vec![pane("%5", "codex", "waiting", "running",
        json!({"pid":123,"started":6,"cwd":peer.slot()}))]);
    fs::write(&hold, "").unwrap();
    assert_eq!(peer.follow(&w)["act"], "network_hold");
    assert_eq!(reservation().2, "reserved");
    fs::remove_file(&hold).unwrap();
    fs::write(&change, "").unwrap();
    assert_eq!(peer.follow(&w)["act"], "network_hold");
    assert_eq!(reservation().2, "registered");
    let key = peer.store.join(format!("credentials/{name}.key"));
    assert!(!key.exists());
    fs::remove_file(change).unwrap();
    fs::remove_file(hold).unwrap();
    assert_eq!(peer.follow(&w)["act"], "register");
    assert!(key.exists());
    assert_eq!(peer.stand.posts(201).len(), 1);
}
