//! Nothing is typed into an OpenCode worker on a peer: Overlord cannot vouch that its input is empty
//! or that nobody types into it meanwhile, so it refuses the exit as it refuses any guarded input.
//! After its report the worker keeps its slot, and every tick names the pane and asks its owner to
//! copy out any unsent text and quit it. The person's quit ends the pane, and the next tick returns
//! a clean slot, even after main took the conversation back. A listing that merely misses the pane
//! returns nothing. Overlord's refusal itself is tested with the daemon.
use super::*;

use super::super::super::delivery::worker_helpers::peer_entry as entry;

#[test]
fn a_reported_opencode_worker_keeps_its_slot_until_a_person_quits_it() {
    check_quit(false);
    check_quit(true);
}

fn check_quit(returned: bool) {
    let w = controller(&["fixture"], &[]);
    let peer = Peer::new(&w);
    switch(&w, "on", true, &["codex"], 0);
    let tree = peer.root.join("slots/1/tree");
    let files = tree.join(".worker/.ac");
    let opencode = |state: &str| pane("%5", "opencode", "native-180", state, json!({"pid":180,"started":180,"cwd":tree,"task":{"finished_at":(state == "idle").then_some(1)}}));
    peer.stand.set(vec![pane("%5", "shell", "", "running", json!({"pid":80,"started":80,"cwd":tree}))]);
    let started = peer.step(&w)["reserve"].clone();
    assert_eq!(started["agent"], "opencode", "{started}");
    let name = started["name"].as_str().unwrap().to_owned();
    fs::write(files.join("agent"), "180").unwrap();
    peer.stand.set(vec![opencode("running")]);
    assert_eq!(entry(&peer.step(&w), &name)["act"], "register");
    // Overlord answers what it answers for every OpenCode screen.
    peer.stand.answers(Some((409, "agent does not report whether its input is clear")));
    // Before its report an idle worker gets no exit at all.
    w.apply("take", &name, json!({"operation":"take","task":TASK,"expected":w.basis_for(TASK)}));
    peer.stand.set(vec![opencode("idle")]);
    let unreported: Value = serde_json::from_slice(&peer.tick(&w).stdout).unwrap();
    let before = entry(&unreported, &name);
    assert_eq!(before["standing"], "stalled", "{before}");
    assert_eq!(before["act"], "look", "{before}");
    assert!(before["says"].as_str().is_some_and(|s| !s.trim().is_empty()), "{before}");
    assert_eq!(peer.stand.posts(409).len(), 0, "nothing is asked to be typed before the report");
    let view = w.show();
    let original = view["comments"].as_array().unwrap().iter().find(|c| c["thread"] == TASK).unwrap().clone();
    w.apply("read", &name, json!({"operation":"acknowledge","thread":TASK,"comment":original["id"],"digest":original["source"]["snapshot"]}));
    let tasks = w.show()["journal"]["tasks"].clone();
    let sortie = tasks.as_array().unwrap().iter().find(|t| t["id"] == TASK).unwrap()["current_sortie"].clone();
    w.apply("report", &name, json!({"operation":"report","task":TASK,"expected":w.basis_for(TASK),"sortie":sortie,"summary":"Reported.","evidence":[{"reference":"fixture","observation":"Reported from the peer"}]}));
    if returned {
        // Main takes the conversation back, as after every report it reviews.
        w.apply("revise", "commander", json!({"operation":"revise","task":TASK,"expected":w.basis_for(TASK),"title":"Peer work","requirements":"Reports again.","consumer":"commander","reason":"Main revised it"}));
        let mine = thread(&w.show(), TASK);
        w.apply("back", MAIN, json!({"operation":"return_thread","thread":TASK,"generation":mine["generation"],"session":name}));
    }
    // After it, every tick asks for the exit, is refused, types nothing and keeps the slot.
    for tick in 1..=2 {
        let held = peer.tick(&w);
        let tick_json: Value = serde_json::from_slice(&held.stdout).unwrap();
        assert!(!held.status.success(), "a held worker needs a person: {tick_json}");
        let says = entry(&tick_json, &name)["says"].as_str().unwrap_or_default().to_owned();
        assert!(says.starts_with(&format!("Look: Worker {name} exit blocked in pane %5")), "{says}");
        assert!(says.ends_with("Ask the pane owner to copy out any unsent text, then quit the agent in pane %5, not its window, and the next peer tick releases a clean slot."), "{says}");
        assert_eq!(peer.stand.posts(409).len(), tick, "one refused exit per tick");
        // Each exit asked Overlord's guard, which is what keeps a draft: the real daemon refuses it.
        let asked = peer.stand.posts(409).last().cloned().unwrap();
        assert_eq!((asked["expect_session_id"].clone(), asked["expect_idle"].clone()), (json!("native-180"), json!(true)), "{asked}");
    }
    assert!(!files.join("exit").exists());
    assert_eq!(ledger(&w).iter().map(|(_, _, s)| s.clone()).collect::<Vec<_>>(), ["registered"]);
    // A listing without the pane, as a tmux error gives while OpenCode still runs, releases nothing.
    assert_eq!(thread(&w.show(), TASK)["session"], if returned { MAIN } else { name.as_str() });
    peer.stand.set(vec![]);
    let missing: Value = serde_json::from_slice(&peer.tick(&w).stdout).unwrap();
    assert_eq!(entry(&missing, &name)["reported"], true, "{missing}");
    assert_eq!(entry(&missing, &name).get("status"), Some(&Value::Null), "{missing}");
    assert_eq!(entry(&missing, &name)["says"], "Look: the pane is gone and no exit was typed", "{missing}");
    assert_eq!(ledger(&w).iter().map(|(_, _, s)| s.clone()).collect::<Vec<_>>(), ["registered"]);
    // The person quits OpenCode with work left in the slot: `enter` writes the status and the
    // window, which runs it by exec, ends with it. The slot is held and the look says why.
    fs::write(files.join("status"), "0").unwrap();
    fs::write(tree.join("left.txt"), "uncommitted").unwrap();
    peer.stand.set(vec![]);
    let dirty = peer.tick(&w);
    let dirty_json: Value = serde_json::from_slice(&dirty.stdout).unwrap();
    assert!(!dirty.status.success(), "{dirty_json}");
    assert_eq!(entry(&dirty_json, &name)["says"], "Look: the session ended and its slot holds uncommitted work", "{dirty_json}");
    assert_eq!(ledger(&w).iter().map(|(_, _, s)| s.clone()).collect::<Vec<_>>(), ["registered"]);
    // Clean, the next tick returns the slot without typing anything.
    fs::remove_file(tree.join("left.txt")).unwrap();
    // After revision the task is ready again, so the same tick's reserve step wants a shell: only the
    // worker's own entry is read here.
    let released: Value = serde_json::from_slice(&peer.tick(&w).stdout).unwrap();
    assert_eq!((entry(&released, &name)["act"].clone(), entry(&released, &name)["standing"].clone()), (json!("release"), json!("released")), "{released}");
    assert_eq!(ledger(&w).iter().find(|(n, _, _)| *n == name).map(|(_, _, s)| s.as_str()), Some("finished"), "the released slot ends its row");
    assert!(peer.stand.posts(200).iter().all(|p| p["expect_session_id"] != "native-180"), "Overlord typed nothing into the worker");
}
