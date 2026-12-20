//! Change the peer restriction after the controller has committed a reply.
use super::*;

pub(super) fn command(peer: &Peer, w: &Workspace) -> Vec<String> {
    let mut command = host_command(w, "fixture");
    if peer.root.join("replace-child").exists() {
        command.splice(0..0, [
            "/bin/sh".into(), "-ec".into(), r#""$@"; printf 2 > "$0""#.into(),
            peer.slot().join("tree/.worker/.ac/agent").display().to_string(),
        ]);
    }
    if peer.root.join("change-path").exists() {
        command.splice(0..0, [
            "/bin/sh".into(), "-ec".into(), r#"
change=$1
shift
"$@"
if test -s "$change"; then : > "$change"; else : > "$0"; fi"#.into(),
            peer.store.join("network-hold").display().to_string(),
            peer.root.join("change-path").display().to_string(),
        ]);
    }
    command
}

#[test]
fn restriction_during_reserve_and_replay_then_one_start() {
    let w = controller(&["fixture", "other"], &["second"]);
    let peer = Peer::new(&w);
    peer.stand.set(vec![peer.shell()]);
    switch(&w, "on", true, &["opencode"], 0);
    fs::create_dir_all(&peer.store).unwrap();
    let hold = peer.store.join("network-hold");
    let change = peer.root.join("change-path");
    let reservation = || ledger(&w).into_iter().find(|row| row.1 == "fixture").unwrap();
    fs::write(&hold, "").unwrap();
    let blocked = peer.step(&w);
    assert_eq!(blocked["act"], "network_hold", "{blocked}");
    assert_eq!(blocked["reserve"]["reason"], "manual");
    assert!(blocked["reserve"]["resume"].is_string());
    let claim = |host| {
        let list = answer(&w, host, discover(host));
        answer(&w, host, nominate(discover(host), &list["offers"][0]))
    };
    assert_eq!(claim("other")["task"], TASK);
    fs::write(&change, "").unwrap();
    fs::remove_file(&hold).unwrap();
    assert_eq!(peer.step(&w)["act"], "network_hold");
    assert_eq!(ledger(&w).len(), 1, "restriction during discovery must prevent nomination");
    // Allow discovery, then restrict on the fresh nomination and its replay.
    fs::write(&change, "skip one reply").unwrap();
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
    let trace = peer.root.join("hold-on-git");
    fs::write(&trace, "").unwrap();
    let late = peer.step(&w);
    assert!(peer.slot().join("tree").exists(), "{late}");
    assert_eq!(late["act"], "network_hold", "{late}");
    assert!(peer.stand.posts(201).is_empty());
    assert!(peer.stand.posts(200).is_empty());
    assert_eq!(reservation().2, "reserved");
    fs::remove_file(trace).unwrap();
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

// Git itself creates the restriction while preparing the worktree, after the reservation.
pub(super) fn trace(peer: &Peer) -> Option<(&'static str, PathBuf)> {
    peer.root.join("hold-on-git").exists().then(|| ("GIT_TRACE", peer.store.join("network-hold")))
}

#[test]
fn restriction_during_create_or_enter_retires_the_empty_pane() {
    for (during_create,agy) in [(true,false),(false,false),(true,true)] {
        let w = controller(&["fixture"], &[]);
        let peer = Peer::new(&w);
        let shell = if agy {
            crate::seat_tick_test::discovery::install(&peer.root, &peer.stand, "agy");
            fs::rename(peer.root.join(".gemini"),peer.root.join("home/.gemini")).unwrap();
            pane("%5","shell","","running",json!({"pid":77,"started":5,"cwd":peer.slot().join("tree")}))
        } else { peer.shell() };
        peer.stand.set(vec![shell.clone()]);
        switch(&w, "on", true, &["opencode"], 0);
        let hold = peer.store.join("network-hold");
        let restrict = move || fs::write(hold, "").unwrap();
        let files = peer.slot().join("tree/.worker/.ac");
        if during_create {
            peer.stand.on_create(restrict);
            assert_eq!(peer.step(&w)["act"], "network_hold");
            assert!(peer.stand.posts(200).is_empty());
        } else {
            let reply = peer.step(&w);
            let name = reply["reserve"]["name"].as_str().unwrap();
            restrict();
            let out = Command::new(env!("CARGO_BIN_EXE_ac"))
                .args(["worker", "enter", name])
                .env("AC_SLOTS", peer.root.join("slots"))
                .env("HOME", peer.root.join("home"))
                .env("CODEX_HOME", peer.root.join("codex-home"))
                .env("TMUX_PANE", "%5")
                .output().unwrap();
            assert!(String::from_utf8_lossy(&out.stderr).contains("network_hold"), "{out:?}");
            assert!(fs::read_to_string(files.join("status")).unwrap().starts_with("not started: "));
            assert!(!files.join("entered").exists());
        }
        assert!(!files.join("agent").exists());
        if agy {
            peer.stand.screen("unfinished draft");
            assert_eq!(peer.follow(&w)["act"], "wait");
            assert!(peer.stand.posts(200).is_empty());
            peer.stand.screen("");
        }
        assert_eq!(peer.follow(&w)["act"], "close");
        peer.stand.set(vec![]);
        assert_eq!(peer.follow(&w)["act"], "release");
        assert_eq!(ledger(&w)[0].2, "finished");
        fs::remove_file(peer.store.join("network-hold")).unwrap();
        peer.stand.set(vec![shell]);
        assert_eq!(peer.step(&w)["act"], "started");
        assert_eq!(peer.step(&w)["act"], "following");
        assert_eq!(peer.stand.posts(201).len(), 2);
    }
}
