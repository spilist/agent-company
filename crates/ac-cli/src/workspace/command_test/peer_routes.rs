//! Peer CLI readiness, model routes and evidence of automatic starts.
use super::*;

#[test]
fn an_old_peer_is_never_left_to_choose_opencode() {
    let w = controller(&["peer-b"], &[]);
    switch(&w, "on", true, &[], 0);
    let at = time();
    let reading = |extra: Value| {
        let mut r = json!({"profile":"recognized","observer":true,"configured":true,
            "quota":{"updated_at":at,"positive":true,"reset_at":null}});
        for (k, v) in extra.as_object().into_iter().flatten() {
            r[k] = v.clone();
        }
        r
    };
    // An older peer: Codex fits, and OpenCode reports a positive Go balance but no free route.
    let mut old = reserve("peer-b");
    old["survey"]["agents"]["opencode"] = reading(json!({}));
    let reply = answer(&w, "peer-b", old.clone());
    assert_eq!(reply["act"], "reserved", "{reply}");
    let skips = |reply: &Value| reply["skip"].as_array().unwrap().iter().any(|s| s == "opencode");
    assert!(skips(&reply), "the peer's own rotation must not reach its Kimi default: {reply}");
    // A lost reply asked again carries the same guard.
    let again = answer(&w, "peer-b", old);
    assert_eq!((again["name"].clone(), skips(&again)), (reply["name"].clone(), true));
    // A replay follows the survey sent with it: once OpenCode reports its free route, it is no
    // longer skipped. A free route claimed for codex is ignored here; the fit test covers quota.
    let mut forged = reserve("peer-b");
    forged["survey"]["agents"]["codex"]["free"] = json!(true);
    forged["survey"]["agents"]["codex"]["quota"]["positive"] = json!(false);
    forged["survey"]["agents"]["opencode"] = reading(json!({"free":true}));
    let current = answer(&w, "peer-b", forged);
    assert_eq!(current["name"], reply["name"]);
    assert!(!skips(&current), "a peer reporting the free route may choose OpenCode: {current}");
}


use crate::seat_tick_test::discovery::{enter, entry::Case};

fn peer_entry(case: Case) {
    let w = controller(&["fixture"], &[]);
    let peer = Peer::new(&w);
    peer.stand.set(vec![pane("%5", "shell", "", "running", json!({"pid":78,"started":7,"cwd":peer.slot().join("tree")}))]);
    case.select(&peer.stand);
    switch(&w, "on", true, &[], 0);
    let started = peer.step(&w);
    assert_eq!(started["agent"], "opencode", "{started}");
    let record: Value = serde_json::from_slice(&fs::read(peer.slot().join("tree/.worker/.ac/worker.json")).unwrap()).unwrap();
    case.before_entry(&peer.root, &peer.stand, &record);
    enter(&peer.root, &peer.root.join("home"), "opencode", started["name"].as_str().unwrap());
}

#[test]
fn quota_boundary_peer_down() { peer_entry(Case::Down); }
#[test]
fn quota_boundary_peer_lost() { peer_entry(Case::Lost); }
#[test]
fn quota_boundary_peer_reset() { peer_entry(Case::Reset); }
#[test]
fn quota_boundary_peer_other_account() { peer_entry(Case::OtherAccount); }
#[test]
fn quota_boundary_peer_positive() { peer_entry(Case::Positive); }
#[test]
fn quota_boundary_peer_age() { peer_entry(Case::Expire); }

pub(super) fn machine(w: &Workspace, agent: &str) -> Value {
    let view = w.show();
    let hosts = view["seat"]["machines"].as_array().unwrap();
    let peer = hosts.iter().find(|m| m["host"] == "fixture").unwrap();
    let agents = peer["agents"].as_array().unwrap();
    agents.iter().find(|a| a["name"] == agent).unwrap().clone()
}

pub(super) fn check_delivery(w: &Workspace, task: &str) {
    let path = w.store.join("worker-peers.json");
    let mut survey = reserve("fixture")["survey"].clone();
    // Changing readiness neither erases a delivery nor proves the timer still runs.
    for (positive, availability) in [(true, "Fit"), (false, "Quota exhausted")] {
        survey["agents"]["codex"]["quota"]["positive"] = json!(positive);
        fs::write(&path, json!({"fixture": survey}).to_string()).unwrap();
        let row = machine(w, "codex");
        assert_eq!(row["availability"], availability);
        assert_eq!(row["pickup"], "unobserved");
        assert_eq!(row["last"]["task"], task);
        assert_eq!(row["last"]["seat_start"], true);
    }
    fs::remove_file(path).unwrap();
}
