//! An OpenCode worker on a peer gets its exit typed only after its report and only when Overlord
//! takes the guarded input. A draft in its prompt refuses the exit: nothing is typed, the slot is
//! kept, and each tick names the pane and who acts until the prompt reads empty and the slot is
//! released. Overlord's own reading of the prompt is tested with the daemon.
use super::*;

use super::super::super::delivery::worker_helpers::peer_entry as entry;

/// What Overlord accepted to type into the CLI whose session is SESSION.
fn typed(peer: &Peer, session: &str) -> usize {
    peer.stand.posts(200).iter().filter(|p| p["expect_session_id"] == session).count()
}

#[test]
fn a_draft_holds_a_reported_opencode_worker_until_its_prompt_reads_empty() {
    let w = controller(&["fixture"], &[]);
    let peer = Peer::new(&w);
    switch(&w, "on", true, &["codex"], 0);
    let tree = peer.root.join("slots/1/tree");
    let opencode = |state: &str| pane("%5", "opencode", "native-180", state, json!({"pid":180,"started":180,"cwd":tree,"task":{"finished_at":(state == "idle").then_some(1)}}));
    peer.stand.set(vec![pane("%5", "shell", "", "running", json!({"pid":80,"started":80,"cwd":tree}))]);
    let started = peer.step(&w)["reserve"].clone();
    assert_eq!(started["agent"], "opencode", "{started}");
    let name = started["name"].as_str().unwrap().to_owned();
    fs::write(tree.join(".worker/.ac/agent"), "180").unwrap();
    peer.stand.set(vec![opencode("running")]);
    assert_eq!(entry(&peer.step(&w), &name)["act"], "register");
    // Before its report an idle worker gets no exit, even with a prompt Overlord would take.
    w.apply("take", &name, json!({"operation":"take","task":TASK,"expected":w.basis_for(TASK)}));
    peer.stand.set(vec![opencode("idle")]);
    let unreported: Value = serde_json::from_slice(&peer.tick(&w).stdout).unwrap();
    assert_eq!(entry(&unreported, &name)["says"], "Look: the agent rests with taken work unreported", "{unreported}");
    assert_eq!(peer.stand.posts(409).len() + typed(&peer, "native-180"), 0, "nothing is typed before the report");
    let view = w.show();
    let original = view["comments"].as_array().unwrap().iter().find(|c| c["thread"] == TASK).unwrap().clone();
    w.apply("read", &name, json!({"operation":"acknowledge","thread":TASK,"comment":original["id"],"digest":original["source"]["snapshot"]}));
    let tasks = w.show()["journal"]["tasks"].clone();
    let sortie = tasks.as_array().unwrap().iter().find(|t| t["id"] == TASK).unwrap()["current_sortie"].clone();
    w.apply("report", &name, json!({"operation":"report","task":TASK,"expected":w.basis_for(TASK),"sortie":sortie,"summary":"Reported.","evidence":[{"reference":"fixture","observation":"Reported from the peer"}]}));
    // After it, a draft in the prompt refuses the exit on every tick and the slot stays held.
    peer.stand.answers(Some((409, "agent input is not clear")));
    for _ in 0..2 {
        let held = peer.tick(&w);
        let tick: Value = serde_json::from_slice(&held.stdout).unwrap();
        assert!(!held.status.success(), "a held worker needs a person: {tick}");
        let says = entry(&tick, &name)["says"].as_str().unwrap_or_default().to_owned();
        assert!(says.contains(&format!("Worker {name} exit blocked in pane %5")), "{says}");
        assert!(says.contains("Ask the pane owner to check, and the next peer tick tries the exit again"), "{says}");
    }
    assert_eq!(typed(&peer, "native-180"), 0, "the draft got nothing joined to it");
    assert!(!tree.join(".worker/.ac/exit").exists());
    assert_eq!(ledger(&w).iter().map(|(_, _, s)| s.clone()).collect::<Vec<_>>(), ["registered"]);
    // Once the prompt reads empty the exit is typed once, the pane closes and the slot returns.
    peer.stand.answers(None);
    assert_eq!(entry(&peer.step(&w), &name)["act"], "exit");
    assert_eq!(typed(&peer, "native-180"), 1);
    peer.stand.set(vec![pane("%5", "shell", "", "running", json!({"pid":80,"started":80,"cwd":tree}))]);
    assert_eq!(entry(&peer.step(&w), &name)["act"], "close");
    peer.stand.set(vec![]);
    assert_eq!(entry(&peer.step(&w), &name)["act"], "release");
    assert_eq!(ledger(&w).iter().map(|(_, _, s)| s.clone()).collect::<Vec<_>>(), ["finished"]);
}
