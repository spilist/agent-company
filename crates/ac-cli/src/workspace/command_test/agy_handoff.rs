use super::*;
use crate::delivery::until;
use std::io::{BufRead, BufReader};
use std::net::TcpListener;

fn reserve() -> (Workspace, Peer, String) {
    let w = controller(&["fixture"], &[]);
    let peer = Peer::new(&w);
    peer.capacity.set("1");
    discovery::install(&peer.root, &peer.stand, "agy");
    let tree = peer.slot().join("tree");
    peer.stand.set(vec![pane(
        "%5",
        "shell",
        "",
        "running",
        json!({"pid":77,"started":5,"cwd":tree}),
    )]);
    switch(&w, "on", true, &[], 0);
    let first = peer.step(&w);
    assert_eq!(first["reserve"]["agent"], "agy");
    (
        w,
        peer,
        first["reserve"]["name"].as_str().unwrap().to_owned(),
    )
}

fn slot(peer: &Peer, args: &[&str]) -> Value {
    let out = Command::new(env!("CARGO_BIN_EXE_ac"))
        .arg("slot")
        .args(args)
        .env("AC_SLOTS", peer.root.join("slots"))
        .env("AC_SLOT_COUNT", "1")
        .output()
        .unwrap();
    assert!(out.status.success(), "test slot operation failed");
    serde_json::from_slice(&out.stdout).unwrap()
}

#[derive(Clone, Copy)]
enum DuringRead {
    Reused,
    ChangedPane,
    ChangedChild,
    ChangedGeneration,
    Exited,
    Started,
    Pending,
    Revoke,
    RevokeAfter,
    Reassigned,
    Unchanged,
}

fn delayed_facts(change: DuringRead) {
    let (w, peer, name) = reserve();
    let tree = peer.slot().join("tree");
    let files = tree.join(".worker/.ac");
    let (mut launcher, live) = discovery::start_agy(&peer.root, &name);
    peer.stand.set(vec![live.clone()]);
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let address = peer.root.join("facts-endpoint");
    fs::write(
        &address,
        format!("http://{}/agent-company", listener.local_addr().unwrap()),
    )
    .unwrap();
    let mut follower = peer.spawn(&w);
    let (mut connection, _) = until("the final worker-facts request", || {
        assert!(
            follower.try_wait().unwrap().is_none(),
            "peer ended before rechecking"
        );
        listener.accept().ok()
    });
    connection.set_nonblocking(false).unwrap();
    let mut request = BufReader::new(&connection);
    let mut line = String::new();
    request.read_line(&mut line).unwrap();
    let route = format!("worker-facts?task={TASK}&retirement=true&release=false");
    assert!(line.starts_with(&format!("GET /agent-company/api/{route} ")));
    loop {
        line.clear();
        if request.read_line(&mut line).unwrap() == 0 || line == "\r\n" {
            break;
        }
    }
    if matches!(change, DuringRead::Revoke) {
        w.apply("withdraw", "commander", json!({"operation":"revoke","grant":format!("{name}-grant"),"reason":"Before final read"}));
    }
    let (status, bytes) = get(
        &w,
        &fs::read_to_string(w.credential(&name)).unwrap(),
        &route,
        "",
    );
    assert_eq!(status, 200);
    let answer: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(answer["routed"], !matches!(change, DuringRead::Revoke));
    assert_eq!(answer["provider_session"], "acp-session");
    assert!(!tree.join(".worker/seen").exists());
    match change {
        DuringRead::Reused => replace(&peer, &files),
        DuringRead::ChangedPane | DuringRead::Started | DuringRead::Pending => {
            let mut moved = live.clone();
            match change {
                DuringRead::Started => moved["started"] = json!(7),
                DuringRead::Pending => moved["pending_questions"] = json!(1),
                _ => moved["session_id"] = json!("different"),
            }
            peer.stand.set(vec![moved]);
        }
        DuringRead::Exited => fs::write(files.join("status"), "1").unwrap(),
        DuringRead::ChangedChild => fs::write(files.join("agent"), "999999").unwrap(),
        DuringRead::ChangedGeneration => fs::write(files.join("acp-generation"), "77:77").unwrap(),
        DuringRead::RevokeAfter => {
            w.apply("withdraw-after", "commander", json!({"operation":"revoke","grant":format!("{name}-grant"),"reason":"After response captured"}));
            w.reject(
                "no-take",
                &name,
                json!({"operation":"take","task":TASK,"expected":w.basis_for(TASK)}),
            );
        }
        DuringRead::Reassigned => return_and_reassign(&w, &name),
        DuringRead::Unchanged | DuringRead::Revoke => (),
    }
    write!(connection,"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",bytes.len()).unwrap();
    connection.write_all(&bytes).unwrap();
    drop(connection);
    let out = follower.wait_with_output().unwrap();
    fs::remove_file(address).unwrap();
    let data: Value = serde_json::from_slice(&out.stdout).unwrap();
    let item = &data["workers"][0];
    if item["act"] == "register" {
        fs::write(files.join("done"), "").unwrap();
        let status = launcher.wait().unwrap();
        if !matches!(change, DuringRead::Reused | DuringRead::RevokeAfter | DuringRead::Reassigned) {
            assert!(status.success());
        }
    } else {
        launcher.kill().unwrap();
        launcher.wait().unwrap();
    }
    let seen = tree.join(".worker/seen").exists();
    if matches!(change, DuringRead::Unchanged) {
        assert_eq!(item["act"], "register");
        assert!(seen);
    } else {
        assert!(
            !seen,
            "the original ACP child received a prompt after the launch changed"
        );
        if !matches!(change, DuringRead::RevokeAfter | DuringRead::Reassigned) {
            assert_eq!(item["act"], "look");
        }
    }
    if matches!(change, DuringRead::Reused) {
        assert_eq!(slot(&peer, &["list"])["slots"][0]["owner"], "replacement");
        assert!(!files.join("status").exists());
    }
}

fn replace(peer: &Peer, files: &Path) {
    let markers = [
        "worker.json",
        "acp-identity",
        "acp-generation",
        "acp-ready",
        "agent",
    ]
    .map(|file| (file, fs::read(files.join(file)).ok()));
    let old = slot(peer, &["list"]);
    slot(
        peer,
        &["release", old["slots"][0]["token"].as_str().unwrap()],
    );
    slot(
        peer,
        &[
            "claim",
            peer.root.join("project").to_str().unwrap(),
            "replacement",
        ],
    );
    fs::create_dir_all(files).unwrap();
    for (file, contents) in markers {
        if let Some(contents) = contents {
            fs::write(files.join(file), contents).unwrap();
        }
    }
    fs::write(files.join("prompt.txt"), "replacement instructions").unwrap();
    assert_eq!(slot(peer, &["list"])["slots"][0]["owner"], "replacement");
}

#[test]
fn agy_receiver_rechecks_the_claim_after_a_delayed_signal() {
    delayed_signal(DuringRead::Reused)
}

#[test]
fn agy_receiver_rechecks_the_generation_after_a_delayed_signal() {
    delayed_signal(DuringRead::ChangedGeneration)
}

#[test]
fn agy_receiver_rechecks_the_grant_after_a_delayed_signal() {
    delayed_signal(DuringRead::RevokeAfter)
}

#[test]
fn agy_receiver_rechecks_the_pane_after_a_delayed_signal() {
    delayed_signal(DuringRead::ChangedPane)
}

#[test]
fn agy_receiver_rejects_a_returned_and_reassigned_route_after_the_signal() {
    delayed_signal(DuringRead::Reassigned)
}

#[test]
fn agy_receiver_rejects_a_returned_and_reassigned_route_after_the_read() {
    delayed_facts(DuringRead::Reassigned)
}

#[test]
fn agy_receiver_rejects_a_reused_pid_after_the_signal() {
    delayed_signal(DuringRead::Started)
}

#[test]
fn agy_receiver_rechecks_a_delayed_grant_response() {
    delayed_facts(DuringRead::RevokeAfter)
}

#[test]
fn agy_receiver_accepts_a_delayed_matching_signal() {
    delayed_signal(DuringRead::Unchanged)
}

fn delayed_signal(change: DuringRead) {
    use std::io::Read;
    use std::os::unix::net::{UnixListener, UnixStream};
    let (w, peer, name) = reserve();
    let tree = peer.slot().join("tree");
    let files = tree.join(".worker/.ac");
    let (mut launcher, live) = discovery::start_agy(&peer.root, &name);
    peer.stand.set(vec![live.clone()]);
    let socket = files.join("acp");
    let original = files.join("old");
    fs::rename(&socket, &original).unwrap();
    let proxy = UnixListener::bind(&socket).unwrap();
    let delayed = std::thread::spawn(move || {
        for attempt in 1..=3 {
            let (mut pass, _) = proxy.accept().unwrap();
            let origin = UnixStream::connect(&original).unwrap();
            let mut identity = String::new();
            BufReader::new(&origin).read_line(&mut identity).unwrap();
            pass.write_all(identity.as_bytes()).unwrap();
            if attempt == 3 {
                let mut flag = [0];
                pass.read_exact(&mut flag).unwrap();
                assert_eq!(flag, [1]);
                return (origin, flag);
            }
        }
        unreachable!()
    });
    assert_eq!(peer.follow(&w)["act"], "register");
    let (mut origin, flag) = delayed.join().unwrap();
    assert!(!tree.join(".worker/seen").exists());
    match change {
        DuringRead::Reused => replace(&peer, &files),
        DuringRead::Reassigned => return_and_reassign(&w, &name),
        DuringRead::ChangedPane | DuringRead::Started => {
            let mut moved = live.clone();
            if matches!(change, DuringRead::Started) {
                moved["started"] = json!(7);
            } else {
                moved["session_id"] = json!("different");
            }
            peer.stand.set(vec![moved]);
        }
        DuringRead::ChangedGeneration => fs::write(files.join("acp-generation"), "77:77").unwrap(),
        DuringRead::RevokeAfter => {
            w.apply("withdraw-after", "commander", json!({"operation":"revoke","grant":format!("{name}-grant"),"reason":"After sender write"}));
            w.reject(
                "no-take",
                &name,
                json!({"operation":"take","task":TASK,"expected":w.basis_for(TASK)}),
            );
        }
        DuringRead::Unchanged => (),
        _ => unreachable!(),
    }
    fs::write(files.join("done"), "").unwrap();
    origin.write_all(&flag).unwrap();
    let status = launcher.wait().unwrap();
    if matches!(change, DuringRead::Unchanged) {
        assert!(status.success());
        assert!(tree.join(".worker/seen").exists());
        return;
    }
    if matches!(change, DuringRead::Reused) {
        assert!(!files.join("status").exists());
    }
    assert!(
        !tree.join(".worker/seen").exists(),
        "old launcher accepted a delayed signal after a material change"
    );
    assert!(!status.success());
}

#[test]
fn agy_final_check_preserves_the_next_claim() {
    delayed_facts(DuringRead::Reused)
}
#[test]
fn agy_final_check_rejects_another_pane_session() {
    delayed_facts(DuringRead::ChangedPane)
}
#[test]
fn agy_final_check_rejects_a_changed_child_marker() {
    delayed_facts(DuringRead::ChangedChild)
}
#[test]
fn agy_final_check_rejects_a_changed_binding() {
    delayed_facts(DuringRead::ChangedGeneration)
}
#[test]
fn agy_final_check_accepts_the_same_waiting_child() {
    delayed_facts(DuringRead::Unchanged)
}

#[test]
fn agy_final_check_rejects_a_changed_started() {
    delayed_facts(DuringRead::Started)
}
#[test]
fn agy_final_check_rejects_a_child_with_pending_questions() {
    delayed_facts(DuringRead::Pending)
}
#[test]
fn agy_final_check_rejects_an_exit_marker() {
    delayed_facts(DuringRead::Exited)
}
#[test]
fn agy_final_check_rejects_a_revoked_grant() {
    delayed_facts(DuringRead::Revoke)
}

#[test]
fn agy_retry_rejects_same_pid_different_start_then_recovers() {
    let (w, peer, name) = reserve();
    let tree = peer.slot().join("tree");
    let files = tree.join(".worker/.ac");
    let (mut launcher, live) = discovery::start_agy(&peer.root, &name);
    peer.stand.set(vec![live.clone()]);
    let cut = discovery::lose_ready(&files);
    let failed: Value = serde_json::from_slice(&peer.tick(&w).stdout).unwrap();
    cut.join().unwrap();
    assert!(failed["says"].as_str().unwrap().contains("Broken pipe"));
    assert!(!tree.join(".worker/seen").exists());
    let mut moved = live.clone();
    moved["started"] = json!(7);
    peer.stand.set(vec![moved]);
    let second: Value = serde_json::from_slice(&peer.tick(&w).stdout).unwrap();
    let second = &second["workers"][0];
    let changed = second["act"] == "register";
    if !changed {
        assert!(!tree.join(".worker/seen").exists());
        peer.stand.set(vec![live]);
        assert_eq!(peer.follow(&w)["act"], "register");
    }
    fs::write(files.join("done"), "").unwrap();
    assert!(launcher.wait().unwrap().success());
    assert!(tree.join(".worker/seen").exists());
    assert!(
        !changed,
        "ACP prompt after observed start changed between attempts"
    );
}

#[test]
fn agy_exit_before_registration_releases_only_a_gone_clean_launch() {
    let (w, peer, name) = reserve();
    let tree = peer.slot().join("tree");
    let files = tree.join(".worker/.ac");
    let cli = peer.root.join("bin/agy");
    fs::remove_file(&cli).unwrap();
    crate::process_support::fixture(&cli, "unit-agy-early-exit");
    let out = Command::new(env!("CARGO_BIN_EXE_ac"))
        .args(["worker", "enter", &name])
        .env("AC_SLOTS", peer.root.join("slots"))
        .env("HOME", peer.root.join("wrong"))
        .env("TMUX_PANE", "%5")
        .output()
        .unwrap();
    assert!(!out.status.success());
    assert!(files.join("agent").exists());
    assert!(files.join("status").exists());
    assert!(!w.credential(&name).exists());
    peer.stand.set(vec![]);
    fs::write(peer.store.join("network-hold"), "").unwrap();
    fs::write(tree.join("unsaved"), "preserve").unwrap();
    let state =
        || serde_json::from_slice::<Value>(&peer.tick(&w).stdout).unwrap()["workers"][0].clone();
    assert_ne!(state()["act"], "release");
    assert_eq!(
        fs::read_to_string(tree.join("unsaved")).unwrap(),
        "preserve"
    );
    fs::rename(tree.join("unsaved"), peer.root.join("saved")).unwrap();
    let result = state();
    assert_eq!(
        result["act"], "release",
        "standing={} status={}",
        result["standing"], result["status"]
    );
    assert!(slot(&peer, &["list"])["slots"][0]["owner"].is_null());
    assert_eq!(
        ledger(&w).iter().find(|(n, _, _)| *n == name).unwrap().2,
        "finished"
    );
}
