//! A worker that reported but whose CLI's input cannot be read keeps its slot and its own entry on
//! every tick, while the peer follows its other worker and reserves new work.
use super::*;

use super::super::super::delivery::worker_helpers::peer_entry as entry;

/// What Overlord was asked to type into the CLI whose session is SESSION.
fn typed(peer: &Peer, session: &str) -> usize {
    peer.stand.posts(200).iter().filter(|p| p["expect_session_id"] == session).count()
}

pub(super) fn report(w: &Workspace, name: &str, task: &str) {
    // An OpenCode worker reports only after acknowledging the task's opening words.
    let view = w.show();
    let comments = view["comments"].as_array().unwrap();
    let original = comments.iter().find(|c| c["thread"] == task).unwrap();
    w.apply(&format!("{name}-read"), name, json!({"operation":"acknowledge","thread":task,"comment":original["id"],"digest":original["source"]["snapshot"]}));
    let tasks = &view["journal"]["tasks"];
    let sortie = tasks.as_array().unwrap().iter().find(|t| t["id"] == task).unwrap()["current_sortie"].clone();
    w.apply(&format!("{name}-report"), name, json!({"operation":"report","task":task,"expected":w.basis_for(task),"sortie":sortie,"summary":"Reported and committed.","evidence":[{"reference":"fixture","observation":"Reported from the peer"}]}));
}

#[test]
fn a_pi_peer_still_needs_a_vacant_slot_after_finish_removed_its_key() {
    let w = controller(&["fixture"], &[]);
    let peer = Peer::new(&w);
    let tree = peer.slot().join("tree");
    let files = tree.join(".worker/.ac");
    switch(&w, "on", true, &[], 0);
    peer.stand.set(vec![peer.shell()]);
    let start = peer.step(&w)["reserve"].clone();
    let name = start["name"].as_str().unwrap();
    let path = files.join("worker.json");
    let mut record: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    record["agent"] = json!("pi");
    fs::write(path, record.to_string()).unwrap();
    fs::write(files.join("entered"), "123").unwrap();
    fs::write(files.join("agent"), "180").unwrap();
    peer.stand.set(vec![pane("%5", "pi", "native", "running", json!({"pid":180,"started":9,"cwd":record["cwd"]}))]);
    assert_eq!(peer.follow(&w)["act"], "register");
    w.apply("take", name, json!({"operation":"take","task":TASK,"expected":w.basis_for(TASK)}));
    report(&w, name, TASK);
    fs::write(files.join("exit"), "").unwrap();
    fs::write(files.join("status"), "0").unwrap();
    let done = answer(&w, "fixture", json!({"op":"finish","name":name,"gone":true}));
    assert_eq!(done["act"], "finished");
    fs::remove_file(peer.store.join(format!("credentials/{name}.key"))).unwrap();
    let count = peer.stand.posts(200).len();
    for cwd in [tree.join("src"), PathBuf::from("unreadable")] {
        peer.stand.set(vec![pane("%8", "shell", "", "running", json!({"pid":122,"started":10,"cwd":cwd}))]);
        assert!(!peer.tick(&w).status.success());
        assert!(files.exists());
    }
    peer.stand.set(vec![peer.shell()]);
    assert_eq!(peer.follow(&w)["act"], "wait");
    peer.stand.set(vec![]);
    assert_eq!(peer.follow(&w)["act"], "release");
    assert!(!files.exists());
    assert_eq!(peer.stand.posts(200).len(), count);
}

#[test]
fn a_reported_worker_held_on_unreadable_input_blocks_neither_its_peer_nor_new_work() {
    let mut w = controller(&["fixture"], &["second"]);
    let peer = Peer::new(&w);
    switch(&w, "on", true, &["codex"], 0);
    let tree = |n: u32| peer.root.join(format!("slots/{n}/tree"));
    let shell = |id: &str, pid: u64, n: u32| pane(id, "shell", "", "running", json!({"pid":pid,"started":pid,"cwd":tree(n)}));
    let opencode = |id: &str, pid: u64, n: u32, state: &str, approx: bool| {
        pane(id, "opencode", &format!("native-{pid}"), state, json!({"pid":pid,"started":pid,"cwd":tree(n),"state_approx":approx,"task":{"finished_at":(state == "idle").then_some(1)}}))
    };
    // A starts on OpenCode in the first slot.
    peer.stand.set(vec![shell("%5", 80, 1)]);
    let started = peer.step(&w)["reserve"].clone();
    assert_eq!((started["act"].clone(), started["task"].clone(), started["agent"].clone()), (json!("started"), json!(TASK), json!("opencode")), "{started}");
    let a = started["name"].as_str().unwrap().to_owned();
    fs::write(tree(1).join(".worker/.ac/agent"), "180").unwrap();
    peer.stand.set(vec![opencode("%5", 180, 1, "running", false)]);
    let registered = peer.step(&w);
    assert_eq!(entry(&registered, &a)["act"], "register", "{registered}");
    // A reports and commits; main revises the task while A still has the conversation, and then
    // Overlord cannot read A's input box.
    let original = json!({"operation":"take","task":TASK,"expected":w.basis_for(TASK)});
    w.apply("take", &a, original.clone());
    report(&w, &a, TASK);
    w.apply("revise", "commander", json!({"operation":"revise","task":TASK,"expected":w.basis_for(TASK),"title":"Peer work","requirements":"Reports again.","consumer":"commander","reason":"Main revised it"}));
    let retake = json!({"operation":"take","task":TASK,"expected":w.basis_for(TASK)});
    w.reject("before", &a, retake.clone());
    restart(&mut w);
    peer.stand.set(vec![opencode("%5", 180, 1, "idle", true), shell("%5", 81, 2)]);
    let before = typed(&peer, "native-180");
    // With every slot taken the peer asks for nothing.
    peer.capacity.set("1");
    let full = peer.step(&w);
    assert_eq!((entry(&full, &a)["act"].clone(), full["reserve"].clone()), (json!("wait"), json!({"act":"idle","free_slots":0})), "{full}");
    assert_eq!(ledger(&w).len(), 1, "nothing was reserved past the peer's slots");
    // With a free slot, B is reserved and started beside the held A.
    peer.capacity.set("5");
    assert_eq!(answer(&w, "fixture", discover("fixture"))["held"][0]["phase"], "reported");
    let next = peer.step(&w);
    let held = entry(&next, &a);
    assert_eq!((held["act"].clone(), held["standing"].clone(), held["reported"].clone()), (json!("wait"), json!("finishing"), json!(true)), "the hold stays visible: {next}");
    let b_start = next["reserve"].clone();
    assert_eq!((b_start["act"].clone(), b_start["task"].clone()), (json!("started"), json!(SECOND)), "{next}");
    w.apply("take", &a, original);
    w.reject("after", &a, retake);
    let b = b_start["name"].as_str().unwrap().to_owned();
    // A's reservation still fences its revised task: nothing on the controller can start it.
    let hand = Command::new(env!("CARGO_BIN_EXE_ac")).args(["worker", "start"]).arg(&w.store).arg(&w.endpoint).arg(w.credential(MAIN))
        .args(["by-hand", TASK, "codex", "%1"]).env("AC_SLOTS", w.directory.path().join("slots")).output().unwrap();
    assert!(String::from_utf8_lossy(&hand.stderr).contains("already holds a slot"), "{hand:?}");
    assert_eq!(typed(&peer, "native-180"), before, "nothing is typed while A's input cannot be read");
    // B progresses through registration while A still waits.
    let unseen = peer.step(&w);
    assert_eq!((entry(&unseen, &a)["act"].clone(), entry(&unseen, &b)["act"].clone(), unseen["reserve"]["act"].clone()), (json!("wait"), json!("wait"), json!("following")), "{unseen}");
    assert_eq!(peer.stand.posts(201).len(), 2, "one window per reservation");
    fs::write(tree(2).join(".worker/.ac/agent"), "181").unwrap();
    let b_running = opencode("%5", 181, 2, "running", false);
    peer.stand.set(vec![opencode("%5", 180, 1, "idle", true), b_running.clone()]);
    let b_registered = peer.step(&w);
    assert_eq!((entry(&b_registered, &a)["act"].clone(), entry(&b_registered, &b)["act"].clone(), b_registered["reserve"]["act"].clone()), (json!("wait"), json!("register"), json!("busy")), "B, unreported, occupies the host: {b_registered}");
    assert_eq!(typed(&peer, "native-180"), before);
    // Reservations in the same second can appear in name order, with B first.
    let check_states = |a_state: &str| {
        let rows = ledger(&w);
        let mut actual: Vec<_> = rows.iter().map(|(n, _, s)| (n.as_str(), s.as_str())).collect();
        let mut expected = [(a.as_str(), a_state), (b.as_str(), "registered")];
        actual.sort_unstable();
        expected.sort_unstable();
        assert_eq!(actual, expected);
    };
    check_states("registered");
    // Once A's input can be read again it exits. When Overlord fails that exit, only A's entry
    // asks a person: B is still followed, the reservation step still runs and the tick fails.
    peer.stand.set(vec![opencode("%5", 180, 1, "idle", false), b_running.clone()]);
    peer.stand.answers(Some((500, "fixture failure")));
    let failed = peer.tick(&w);
    let failed_tick: Value = serde_json::from_slice(&failed.stdout).unwrap();
    assert!(!failed.status.success(), "{failed_tick}");
    assert_eq!((failed_tick["act"].clone(), entry(&failed_tick, &a)["act"].clone(), entry(&failed_tick, &b)["act"].clone(), failed_tick["reserve"]["act"].clone()), (json!("look"), json!("look"), json!("wait"), json!("busy")), "{failed_tick}");
    assert!(!tree(1).join(".worker/.ac/exit").exists(), "a failed exit is not marked as typed");
    peer.stand.answers(None);
    let exit = peer.step(&w);
    assert_eq!((entry(&exit, &a)["act"].clone(), entry(&exit, &b)["act"].clone()), (json!("exit"), json!("wait")), "{exit}");
    assert_eq!(typed(&peer, "native-180"), before + 1);
    peer.stand.set(vec![shell("%5", 80, 1), b_running.clone()]);
    assert_eq!(entry(&peer.step(&w), &a)["act"], "close");
    peer.stand.set(vec![b_running]);
    let released = peer.step(&w);
    assert_eq!((entry(&released, &a)["act"].clone(), entry(&released, &b)["act"].clone(), released["reserve"]["act"].clone()), (json!("release"), json!("wait"), json!("busy")), "{released}");
    check_states("finished");
    let view = w.show();
    assert_eq!((thread(&view, TASK)["session"].clone(), thread(&view, SECOND)["session"].clone()), (json!(MAIN), json!(b)));
    // A finish whose reply was lost: the controller ended B and gave SECOND back while B's slot
    // is still held here. A new reservation of SECOND gets no second slot on this peer.
    w.apply("cancel", "commander", json!({"operation":"cancel","task":TASK,"expected":w.basis_for(TASK),"reason":"Only SECOND is left"}));
    assert_eq!(answer(&w, "fixture", json!({"op":"finish","name":b,"gone":true}))["act"], "finished");
    let windows = peer.stand.posts(201).len();
    let lost = peer.tick(&w);
    let lost_tick: Value = serde_json::from_slice(&lost.stdout).unwrap();
    assert!(!lost.status.success(), "{lost_tick}");
    assert_eq!((entry(&lost_tick, &b)["act"].clone(), lost_tick["reserve"]["act"].clone(), lost_tick["reserve"]["task"].clone()), (json!("look"), json!("look"), json!(SECOND)), "{lost_tick}");
    assert_eq!(peer.stand.posts(201).len(), windows, "no second window for one task");
}

#[test]
fn cancellation_returns_authority_but_keeps_the_live_slot() {
    let mut w = controller(&["fixture"], &["second", "third"]);
    let peer = Peer::new(&w);
    switch(&w, "on", true, &[], 0);
    peer.stand.set(vec![peer.shell()]);
    let start = peer.step(&w);
    let name = start["reserve"]["name"].as_str().unwrap();
    let files = peer.slot().join("tree/.worker/.ac");
    fs::write(files.join("agent"), "123").unwrap();
    let pane = |state: &str| pane("%5", "codex", "native-a", state, json!({"pid":123,"started":6,"cwd":peer.slot(),"task":{"finished_at":1}}));
    peer.stand.set(vec![pane("running")]);
    assert_eq!(peer.follow(&w)["act"], "register");
    w.apply("take",name,json!({"operation":"take","task":TASK,"expected":w.basis_for(TASK)}));
    w.apply("cancel","commander",json!({"operation":"cancel","task":TASK,"expected":w.basis_for(TASK),"reason":"Stop this task"}));
    let source = w.show()["comments"][0]["source"].clone();
    w.apply("extra","commander",json!({"operation":"grant","session":name,"scope":{"kind":"target","key":format!("task:{THIRD}")},"capabilities":["work"],"source":source,"reason":"Independent work grant"}));
    // An older peer's read of this cancelled worker is refused, and the refusal outlives the
    // host's next successful request, so the reach reading still shows it.
    let key = fs::read_to_string(w.credential(name)).unwrap();
    assert_ne!(get(&w, &key, &format!("worker-facts?task={TASK}"), "").0, 200);
    peer.stand.set(vec![pane("idle")]);
    let held = peer.step(&w);
    assert_eq!(held["reserve"]["act"], "busy", "{held}");
    let kept = |kind: &str| -> Value {
        let db = rusqlite::Connection::open(w.store.join("worker-resume.sqlite")).unwrap();
        let row = db.query_row("SELECT value FROM seat_state WHERE key=?1", [format!("peer_{kind}_fixture")], |r| r.get::<_, String>(0));
        serde_json::from_str(&row.unwrap()).unwrap()
    };
    assert_eq!(kept("request")["ok"], true);
    assert!(kept("refusal")["problem"].as_str().unwrap().contains("Update the peer"));
    assert_eq!(thread(&w.show(),TASK)["session"], MAIN);
    w.apply("remove","commander",json!({"operation":"revoke","grant":"extra","reason":"No remaining authority"}));
    restart(&mut w);
    peer.stand.set(vec![pane("idle"), super::pane("%5","shell","","running",json!({"pid":78,"started":7,"cwd":peer.root.join("slots/2/tree")}))]);
    let next = peer.step(&w);
    assert_eq!(next["reserve"]["task"], SECOND, "{next}");
    assert_eq!(entry(&next,name)["act"], "wait");
    w.apply("later","commander",json!({"operation":"grant","session":name,"scope":{"kind":"target","key":format!("task:{THIRD}")},"capabilities":["work"],"source":source,"reason":"After B started"}));
    let third = thread(&w.show(), THIRD);
    w.apply("route-third",MAIN,json!({"operation":"assign","thread":THIRD,"session":name,"generation":third["generation"],"expected":third["basis"]["task"]["expected"],"reason":"Route after regrant"}));
    // Wait for the delivery loop to observe this ready pane after reassignment.
    super::super::super::delivery::until("retired input", || {
        let view = w.show();
        let sent = view["delivery"]["attempts"].as_array()?.iter()
            .any(|a| a["session"] == name && a["thread"] == THIRD);
        assert!(!sent, "third task reached the retired worker");
        view["delivery"]["receivers"].as_array()?.iter().find(|r| r["session"] == name)?
            ["detail"].as_str()?.contains("has retired").then_some(())
    });
    w.reject("cross",name,json!({"operation":"take","task":THIRD,"expected":w.basis_for(THIRD)}));
    assert_eq!(typed(&peer, "native-a"), 0);
    assert!(files.exists());
    peer.stand.set(vec![]);
    fs::write(files.join("status"), "0").unwrap();
    let released: Value = serde_json::from_slice(&peer.tick(&w).stdout).unwrap();
    assert_eq!(entry(&released,name)["act"], "release", "{released}");
}
