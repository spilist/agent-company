use super::*;
use super::super::super::delivery::worker_helpers::peer_entry as entry;
use std::path::PathBuf;

fn slot_tree(peer: &Peer, name: &str) -> PathBuf {
    let out = Command::new(env!("CARGO_BIN_EXE_ac"))
        .args(["slot", "list"])
        .env("AC_SLOTS", peer.root.join("slots"))
        .output()
        .unwrap();
    let value: Value = serde_json::from_slice(&out.stdout).unwrap();
    let row = value["slots"].as_array().unwrap().iter().find(|row| row["owner"] == name).unwrap();
    PathBuf::from(row["tree"].as_str().unwrap())
}

fn live(tree: &Path, agent: &str, session: &str, pid: u64, state: &str, finished: Value) -> Value {
    let cwd = if agent == "codex" { tree.parent().unwrap() } else { tree };
    pane("%5", agent, session, state, json!({"pid":pid,"started":pid,"cwd":cwd,"task":{"finished_at":finished}}))
}

#[test]
fn two_seats_start_work_and_return_within_one_host_capacity() {
    let w = controller(&["fixture"], &["second", "third"]);
    w.apply("other-worker", "commander", json!({"operation":"register","session":"other","engine":"codex","provider_session":"other","label":"Other"}));
    assert!(Command::new(env!("CARGO_BIN_EXE_ac")).args(["workspace","key"]).arg(&w.store).arg("other").output().unwrap().status.success());
    let source = w.show()["comments"][0]["source"].clone();
    w.apply("standing", "commander", json!({"operation":"grant","session":"other","scope":{"kind":"company"},"capabilities":["work"],"source":source,"reason":"Shared worker pool"}));
    let peer = Peer::new(&w);
    peer.capacity.set("2");
    peer.stand.set(vec![peer.shell()]);
    switch(&w, "on", true, &[], 0);
    let first = peer.step(&w)["reserve"].clone();
    assert_eq!((first["act"].clone(), first["task"].clone(), first["agent"].clone()), (json!("started"), json!(TASK), json!("codex")), "{first}");
    w.reject("race", "other", json!({"operation":"take","task":TASK,"expected":w.basis_for(TASK)}));
    let a = first["name"].as_str().unwrap().to_owned();
    peer.stand.set(vec![peer.shell(), pane("%5", "shell", "", "running", json!({"pid":78,"started":78,"cwd":peer.root.join("slots/2/tree")}))]);
    let second = peer.step(&w)["reserve"].clone();
    assert_eq!((second["act"].clone(), second["task"].clone(), second["agent"].clone()), (json!("started"), json!(SECOND), json!("opencode")), "second seat starts before the first registers: {second}");
    let b = second["name"].as_str().unwrap().to_owned();
    assert_eq!(peer.stand.posts(201).len(), 2, "two windows");
    let full = peer.step(&w);
    assert_eq!(full["reserve"], json!({"act":"idle","free_slots":0}), "{full}");
    assert_eq!(ledger(&w).len(), 2, "the third task waits while two seats are used");
    let trees = (slot_tree(&peer, &a), slot_tree(&peer, &b));
    fs::write(trees.0.join(".worker/.ac/agent"), "123").unwrap();
    fs::write(trees.1.join(".worker/.ac/agent"), "124").unwrap();
    peer.stand.set(vec![live(&trees.0, "codex", "native-a", 123, "running", Value::Null), live(&trees.1, "opencode", "native-b", 124, "running", Value::Null)]);
    let registered = peer.step(&w);
    assert_eq!(entry(&registered, &a)["act"], "register", "{registered}");
    assert_eq!(entry(&registered, &b)["act"], "register", "{registered}");
    for (name, task) in [(&a, TASK), (&b, SECOND)] {
        w.apply(&format!("take-{task}"), name, json!({"operation":"take","task":task,"expected":w.basis_for(task)}));
    }
    super::retire::report(&w, &a, TASK);
    super::retire::report(&w, &b, SECOND);
    let view = w.show();
    for task in [TASK, SECOND] {
        let entry = view["journal"]["tasks"].as_array().unwrap().iter().find(|t| t["id"] == task).unwrap();
        assert_eq!(entry["state"]["phase"], "reported", "{entry}");
    }
    switch(&w, "off-for-release", false, &[], 1);
    peer.stand.set(vec![live(&trees.0, "codex", "native-a", 123, "idle", json!(1)), live(&trees.1, "opencode", "native-b", 124, "idle", json!(1))]);
    let exited = peer.step(&w);
    assert_eq!((entry(&exited, &a)["act"].clone(), entry(&exited, &b)["act"].clone()), (json!("exit"), json!("exit")), "{exited}");
    let shells = vec![
        pane("%5", "shell", "", "running", json!({"pid":77,"started":5,"cwd":trees.0.parent().unwrap()})),
        pane("%5", "shell", "", "running", json!({"pid":78,"started":78,"cwd":trees.1})),
    ];
    peer.stand.set(shells);
    let closed = peer.step(&w);
    assert_eq!((entry(&closed, &a)["act"].clone(), entry(&closed, &b)["act"].clone()), (json!("close"), json!("close")), "{closed}");
    peer.stand.set(vec![]);
    let released = peer.step(&w);
    assert_eq!((entry(&released, &a)["act"].clone(), entry(&released, &b)["act"].clone()), (json!("release"), json!("release")), "{released}");
    assert_eq!(ledger(&w).len(), 2);
    let rows = ledger(&w);
    assert!(rows.iter().all(|(_, _, s)| s == "finished"), "{rows:?}");
    let view = w.show();
    let slots: Value = serde_json::from_slice(&Command::new(env!("CARGO_BIN_EXE_ac")).args(["slot","list"]).env("AC_SLOTS", peer.root.join("slots")).output().unwrap().stdout).unwrap();
    assert!(slots["slots"].as_array().unwrap().iter().all(|s| s["owner"].is_null()), "{slots}");
    assert_eq!(thread(&view, TASK)["session"], MAIN);
    assert_eq!(thread(&view, SECOND)["session"], MAIN);
    switch(&w, "on-for-third", true, &[], 2);
    peer.stand.set(vec![peer.shell(), pane("%5", "shell", "", "running", json!({"pid":78,"started":78,"cwd":peer.root.join("slots/2/tree")}))]);
    let third = peer.step(&w)["reserve"].clone();
    assert_eq!((third["act"].clone(), third["task"].clone(), third["agent"].clone()), (json!("started"), json!(THIRD), json!("codex")), "{third}");
}

#[test]
fn one_working_worker_does_not_block_the_remaining_free_seat() {
    let w = controller(&["fixture", "other"], &["second", "third"]);
    let peer = Peer::new(&w);
    peer.capacity.set("1");
    peer.stand.set(vec![peer.shell()]);
    switch(&w, "on", true, &[], 0);
    let first = peer.step(&w)["reserve"].clone();
    let a = first["name"].as_str().unwrap().to_owned();
    let tree = slot_tree(&peer, &a);
    fs::write(tree.join(".worker/.ac/agent"), "123").unwrap();
    peer.stand.set(vec![live(&tree, "codex", "native-a", 123, "running", Value::Null)]);
    assert_eq!(entry(&peer.step(&w), &a)["act"], "register");
    let mut query = discover("fixture");
    query["free_slots"] = json!(1);
    query["held"] = json!([a]);
    let list = answer(&w, "fixture", query.clone());
    assert_eq!(list["act"], "offers", "one registered worker leaves the second seat free: {list}");
    let row = |task: &str| list["offers"].as_array().unwrap().iter().find(|r| r["task"] == task).unwrap().clone();
    let nominate = |task: &str| {
        let mut request = nominate(discover("fixture"), &row(task));
        request["free_slots"] = json!(1);
        request["held"] = json!([a]);
        request
    };
    let (left, right) = (host(&w, "fixture", &nominate(SECOND)), host(&w, "fixture", &nominate(THIRD)));
    let (left, right) = (success(left.wait_with_output().unwrap()), success(right.wait_with_output().unwrap()));
    let acts = [left["act"].as_str().unwrap(), right["act"].as_str().unwrap()];
    assert!(acts == ["reserved", "idle"] || acts == ["idle", "reserved"], "{left} {right}");
    let (won, other) = if acts[0] == "reserved" { (&left, &right) } else { (&right, &left) };
    assert_eq!(won["act"], "reserved");
    assert_eq!(other["act"], "idle");
    assert_eq!(other["reason"], "stale");
    let name = won["name"].as_str().unwrap().to_owned();
    let replay = answer(&w, "fixture", query);
    assert_eq!((replay["act"].clone(), replay["name"].clone()), (json!("reserved"), json!(name)));
    let mut old = discover("fixture");
    old["free_slots"] = json!(1);
    let old_replay = answer(&w, "fixture", old);
    assert_eq!((old_replay["act"].clone(), old_replay["name"].clone()), (json!("reserved"), json!(name)));
    let rows = ledger(&w);
    assert_eq!(rows.iter().filter(|(_, h, s)| h == "fixture" && s != "finished").count(), 2, "{rows:?}");
    assert_eq!(rows.iter().filter(|(_, _, s)| s == "reserved").count(), 1, "{rows:?}");
}

#[test]
fn a_cancelled_unheld_reservation_is_finished_without_launching() {
    let w = controller(&["fixture"], &[]);
    switch(&w, "on", true, &[], 0);
    let list = answer(&w, "fixture", discover("fixture"));
    let mut request = nominate(discover("fixture"), &list["offers"][0]);
    request["held"] = json!([]);
    let reserved = answer(&w, "fixture", request);
    assert_eq!(reserved["act"], "reserved", "{reserved}");
    w.apply("cancel", "commander", json!({"operation":"cancel","task":TASK,"expected":w.basis_for(TASK),"reason":"Not needed"}));
    let mut after = discover("fixture");
    after["held"] = json!([]);
    let idle = answer(&w, "fixture", after);
    assert_eq!(idle["act"], "idle", "{idle}");
    let rows = ledger(&w);
    assert!(rows.iter().all(|(_, _, state)| state == "finished"), "{rows:?}");
}

#[test]
fn a_finish_marker_retries_a_lost_finish_reply_and_releases_the_slot() {
    let w = controller(&["fixture"], &[]);
    let peer = Peer::new(&w);
    peer.capacity.set("1");
    peer.stand.set(vec![peer.shell()]);
    switch(&w, "on", true, &[], 0);
    let started = peer.step(&w)["reserve"].clone();
    let name = started["name"].as_str().unwrap().to_owned();
    let tree = slot_tree(&peer, &name);
    fs::write(tree.join(".worker/.ac/agent"), "123").unwrap();
    peer.stand.set(vec![live(&tree, "codex", "native-a", 123, "running", Value::Null)]);
    assert_eq!(entry(&peer.step(&w), &name)["act"], "register");
    w.apply("take", &name, json!({"operation":"take","task":TASK,"expected":w.basis_for(TASK)}));
    super::retire::report(&w, &name, TASK);
    peer.stand.set(vec![live(&tree, "codex", "native-a", 123, "idle", json!(1))]);
    assert_eq!(entry(&peer.step(&w), &name)["act"], "exit");
    peer.stand.set(vec![pane("%5", "shell", "", "running", json!({"pid":77,"started":5,"cwd":tree.parent().unwrap()}))]);
    assert_eq!(entry(&peer.step(&w), &name)["act"], "close");
    assert_eq!(answer(&w, "fixture", json!({"op":"finish","name":name,"gone":true}))["act"], "finished");
    fs::write(tree.join(".worker/.ac/finish"), "").unwrap();
    peer.stand.set(vec![]);
    let recovered = peer.step(&w);
    assert_eq!(entry(&recovered, &name)["act"], "release", "{recovered}");
    let slots: Value = serde_json::from_slice(&Command::new(env!("CARGO_BIN_EXE_ac")).args(["slot","list"]).env("AC_SLOTS", peer.root.join("slots")).output().unwrap().stdout).unwrap();
    assert!(slots["slots"].as_array().unwrap().iter().all(|s| s["owner"].is_null()), "{slots}");
    assert!(ledger(&w).iter().all(|(_, _, state)| state == "finished"));
}

#[test]
fn extra_work_authority_is_fenced_until_revoked_and_peer_take_stays_on_its_task() {
    let w = controller(&["fixture"], &["second"]);
    let peer = Peer::new(&w);
    peer.capacity.set("1");
    peer.stand.set(vec![peer.shell()]);
    switch(&w, "on", true, &[], 0);
    let started = peer.step(&w)["reserve"].clone();
    let a = started["name"].as_str().unwrap().to_owned();
    let tree = slot_tree(&peer, &a);
    fs::write(tree.join(".worker/.ac/agent"), "123").unwrap();
    peer.stand.set(vec![live(&tree, "codex", "native-a", 123, "running", Value::Null)]);
    assert_eq!(entry(&peer.step(&w), &a)["act"], "register");
    let source = w.show()["comments"][0]["source"].clone();
    w.apply("extra", "commander", json!({"operation":"grant","session":a,"scope":{"kind":"target","key":format!("task:{SECOND}")},"capabilities":["work"],"source":source,"reason":"Extra work"}));
    let mut query = discover("fixture");
    query["free_slots"] = json!(1);
    query["held"] = json!([a]);
    let blocked = answer(&w, "fixture", query.clone());
    assert!(blocked["offers"].as_array().is_none_or(|rows| !rows.iter().any(|row| row["task"] == SECOND)), "{blocked}");
    w.reject("wrong-task", &a, json!({"operation":"take","task":SECOND,"expected":w.basis_for(SECOND)}));
    w.apply("revoke", "commander", json!({"operation":"revoke","grant":"extra","reason":"No extra work"}));
    let allowed = answer(&w, "fixture", query);
    assert!(allowed["offers"].as_array().unwrap().iter().any(|row| row["task"] == SECOND), "{allowed}");
}

#[test]
fn a_cleanly_released_registered_slot_is_unconfirmed_and_recovers_by_host_finish() {
    let w = controller(&["fixture"], &["second"]);
    let peer = Peer::new(&w);
    peer.capacity.set("1");
    peer.stand.set(vec![peer.shell()]);
    switch(&w, "on", true, &[], 0);
    let started = peer.step(&w)["reserve"].clone();
    let a = started["name"].as_str().unwrap().to_owned();
    let tree = slot_tree(&peer, &a);
    fs::write(tree.join(".worker/.ac/agent"), "123").unwrap();
    peer.stand.set(vec![live(&tree, "codex", "native-a", 123, "running", Value::Null)]);
    assert_eq!(entry(&peer.step(&w), &a)["act"], "register");
    let slots: Value = serde_json::from_slice(&Command::new(env!("CARGO_BIN_EXE_ac")).args(["slot","list"]).env("AC_SLOTS", peer.root.join("slots")).output().unwrap().stdout).unwrap();
    let token = slots["slots"].as_array().unwrap().iter().find(|row| row["owner"] == a).unwrap()["token"].as_str().unwrap().to_owned();
    assert!(Command::new(env!("CARGO_BIN_EXE_ac")).args(["slot","release"]).arg(token).env("AC_SLOTS", peer.root.join("slots")).output().unwrap().status.success());
    let mut query = discover("fixture");
    query["free_slots"] = json!(1);
    query["held"] = json!([]);
    let reply = answer(&w, "fixture", query);
    assert_eq!((reply["act"].clone(), reply["reason"].clone()), (json!("idle"), json!("held")), "{reply}");
    let held = reply["held"].as_array().unwrap().iter().find(|row| row["owner"] == a).unwrap().clone();
    assert_eq!(held["phase"], "held", "the released registered worker is unconfirmed: {held}");
    assert_eq!(answer(&w, "fixture", json!({"op":"finish","name":a,"gone":true}))["act"], "finished");
    assert!(ledger(&w).iter().all(|(_, _, state)| state == "finished"));
}

#[path = "peer_occupancy.rs"]
mod occupancy;

#[test]
fn returning_only_the_route_invalidates_a_reservation_even_with_an_old_board() {
    let mut w = controller(&["fixture"], &[]);
    switch(&w, "on", true, &[], 0);
    let query = discover("fixture");
    let list = answer(&w, "fixture", query.clone());
    let claim = nominate(query.clone(), &list["offers"][0]);
    let reserved = answer(&w, "fixture", claim.clone());
    assert_eq!(reserved["act"], "reserved");
    let (status, board) = get(&w, &fs::read_to_string(w.credential(MAIN)).unwrap(), "state?seat=true", "");
    assert_eq!(status, 200);
    let basis = w.basis_for(TASK);
    let route = thread(&w.show(), TASK)["generation"].clone();
    w.apply("back", MAIN, json!({"operation":"return_thread","thread":TASK,"session":MAIN,"generation":route}));
    assert_eq!(w.basis_for(TASK), basis);
    assert_ne!(thread(&w.show(), TASK)["generation"], route);
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    w.endpoint = format!("http://{}/agent-company", listener.local_addr().unwrap());
    let server = std::thread::spawn(move || {
        use std::io::BufRead;
        for stream in listener.incoming().take(2) {
            let mut stream = stream.unwrap();
            for line in std::io::BufReader::new(&stream).lines() {
                if line.unwrap().is_empty() { break; }
            }
            write!(stream, "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", board.len()).unwrap();
            stream.write_all(&board).unwrap();
        }
    });
    let reply = answer(&w, "fixture", query);
    assert_ne!(reply["act"], "reserved", "{reply}");
    assert_eq!(answer(&w, "fixture", claim)["reason"], "stale");
    server.join().unwrap();
    let rows = ledger(&w);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].2, "finished");
}
