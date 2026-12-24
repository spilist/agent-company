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
    let mut old = discover("peer-b");
    old["survey"]["agents"]["opencode"] = reading(json!({}));
    let list = answer(&w, "peer-b", old.clone());
    let reply = answer(&w, "peer-b", nominate(old.clone(), &list["offers"][0]));
    assert_eq!(reply["act"], "reserved", "{reply}");
    let skips = |reply: &Value| reply["skip"].as_array().unwrap().iter().any(|s| s == "opencode");
    assert!(skips(&reply), "the peer's own rotation must not reach its Kimi default: {reply}");
    // A lost reply asked again carries the same guard.
    let again = answer(&w, "peer-b", old);
    assert_eq!((again["name"].clone(), skips(&again)), (reply["name"].clone(), true));
    // A replay follows the survey sent with it: once OpenCode reports its free route, it is no
    // longer skipped. A free route claimed for codex is ignored here; the fit test covers quota.
    let mut forged = discover("peer-b");
    forged["survey"]["agents"]["codex"]["free"] = json!(true);
    forged["survey"]["agents"]["codex"]["quota"]["positive"] = json!(false);
    forged["survey"]["agents"]["opencode"] = reading(json!({"free":true}));
    let current = answer(&w, "peer-b", forged);
    assert_eq!(current["name"], reply["name"]);
    assert!(!skips(&current), "a peer reporting the free route may choose OpenCode: {current}");
}


use crate::seat_tick_test::discovery::{enter, entry::{self, Case}};

fn peer_entry(case: Case) {
    let w = controller(&["fixture"], &[]);
    let peer = Peer::new(&w);
    peer.stand.set(vec![pane("%5", "shell", "", "running", json!({"pid":78,"started":7,"cwd":peer.slot().join("tree")}))]);
    case.select(&peer.stand);
    switch(&w, "on", true, &[], 0);
    let started = peer.step(&w)["reserve"].clone();
    assert_eq!(started["agent"], "opencode", "{started}");
    let record: Value = serde_json::from_slice(&fs::read(peer.slot().join("tree/.worker/.ac/worker.json")).unwrap()).unwrap();
    case.before_entry(&peer.root, &peer.stand, &record);
    let name = started["name"].as_str().unwrap();
    let home = peer.root.join("home");
    if matches!(case, Case::Positive) {
        entry::swap_during_read(&peer.root, &home, &peer.stand, name);
    }
    enter(&peer.root, &home, "opencode", name);
}

#[test]
fn quota_boundary_peer_down() { peer_entry(Case::Down); }
#[test]
fn quota_boundary_peer_reset() { peer_entry(Case::Reset); }
#[test]
fn quota_boundary_peer_other_account() { peer_entry(Case::OtherAccount); }
#[test]
fn quota_boundary_peer_positive_after_login_restore() { peer_entry(Case::Positive); }
#[test]
fn quota_boundary_peer_age() { peer_entry(Case::Expire); }

#[test]
fn the_survey_board_reservation_and_launch_read_the_allowance_of_the_listed_models() {
    let w = controller(&["fixture"], &[]);
    let peer = Peer::new(&w);
    crate::seat_tick_test::discovery::install(&peer.root, &peer.stand, "agy");
    let at = time();
    let windows = |left: u64| json!([{"label":"5h","remaining":left,"resets_at":at / 1000 + 600},{"label":"7d","remaining":left,"resets_at":at / 1000 + 600}]);
    peer.stand.quotas(json!({"accounts":[{"id":"google:1a40d318853e04e906f7","provider":"google","gemini":true,
        "updated_at":at,"windows":windows(0),"other_windows":windows(70)}]}));
    peer.stand.set(vec![pane("%5", "shell", "", "running", json!({"pid":77,"started":5,"cwd":peer.slot().join("tree")}))]);
    let choose = |models: Value, expected: u64| {
        w.apply(&format!("models-{expected}"), "commander", json!({"operation":"seat_loop","enabled":true,"skip":[],"models":{"agy":models},"reason":"Fixture models","expected":expected}));
        let survey = success(peer.worker(&w).arg("survey").output().unwrap());
        fs::write(w.store.join("worker-peers.json"), json!({"fixture": survey}).to_string()).unwrap();
        (machine(&w, "agy")["availability"].clone(), peer.step(&w)["reserve"].clone())
    };
    let (board, refused) = choose(json!(["gemini-helium-high"]), 0);
    assert_eq!(board, "Quota exhausted");
    assert_eq!((&refused["reason"], &refused["fit"]), (&json!("ineligible"), &json!(false)), "{refused}");
    assert!(ledger(&w).is_empty());
    let (board, started) = choose(json!(["gemini-helium-high", "claude-sonnet-5-5-high"]), 1);
    assert_eq!(board, "Fit");
    assert_eq!((&started["act"], &started["agent"]), (&json!("started"), &json!("agy")), "{started}");
    let record: Value = serde_json::from_slice(&fs::read(peer.slot().join("tree/.worker/.ac/worker.json")).unwrap()).unwrap();
    assert_eq!(record["model"], "claude-sonnet-5-5-high");
}

pub(super) fn machine(w: &Workspace, agent: &str) -> Value {
    let view = w.show();
    let hosts = view["seat"]["machines"].as_array().unwrap();
    let peer = hosts.iter().find(|m| m["host"] == "fixture").unwrap();
    let agents = peer["agents"].as_array().unwrap();
    agents.iter().find(|a| a["name"] == agent).unwrap().clone()
}

pub(super) fn check_delivery(w: &Workspace, task: &str) {
    // A count of one could still be the idle alert. Only a receipt for this
    // exact report should clear main's last pending notice before release.
    let view = w.show_as(MAIN);
    let report = view["comments"].as_array().unwrap().iter().find(|c| c["id"] == "peer-report").unwrap();
    assert!(report["body"].as_str().unwrap().contains("report:ws-peer-report"));
    w.apply("read-report", MAIN, json!({"operation":"acknowledge","thread":task,"comment":report["id"],"digest":report["source"]["snapshot"]}));
    assert_eq!(crate::delivery::worker_helpers::main_pending(w, task), 0);

    let path = w.store.join("worker-peers.json");
    let mut survey = discover("fixture")["survey"].clone();
    // Changing readiness neither erases a delivery nor proves the timer still runs.
    for (positive, availability) in [(true, "Fit"), (false, "Quota exhausted")] {
        survey["agents"]["codex"]["quota"]["positive"] = json!(positive);
        fs::write(&path, json!({"fixture": survey}).to_string()).unwrap();
        let row = machine(w, "codex");
        assert_eq!(row["availability"], availability);
        assert_eq!(row["last"]["task"], task);
        assert_eq!(row["last"]["seat_start"], true);
    }
    fs::remove_file(path).unwrap();
}

/// One authenticated GET as the peer sends it, without decoding; ENCODING asks for compression.
pub(super) fn get(w: &Workspace, key: &str, route: &str, encoding: &str) -> (u16, Vec<u8>) {
    let agent: ureq::Agent = ureq::Agent::config_builder().http_status_as_error(false).build().into();
    let mut request = agent.get(format!("{}/api/{route}", w.endpoint)).header("authorization", format!("Bearer {}", key.trim()));
    if !encoding.is_empty() {
        request = request.header("accept-encoding", encoding);
    }
    let mut response = request.call().unwrap();
    let status = response.status().as_u16();
    (status, response.body_mut().with_config().limit(64 << 20).read_to_vec().unwrap())
}

/// Check the compact reply against `/state` for this fixture's own session and take.
pub(super) fn observed(w: &Workspace, name: &str, task: &str) -> Value {
    let key = fs::read_to_string(w.credential(name)).unwrap();
    let (status, small) = get(w, &key, &format!("worker-facts?task={task}"), "");
    assert_eq!(status, 200, "{}", String::from_utf8_lossy(&small));
    let (_, whole) = get(w, &key, "state", "");
    let (facts, view): (Value, Value) = (serde_json::from_slice(&small).unwrap(), serde_json::from_slice(&whole).unwrap());
    let find = |list: &Value, field: &str, id: &Value| list.as_array().unwrap().iter().find(|i| i[field] == *id).cloned();
    let me = json!(name);
    let entry = find(&view["journal"]["tasks"], "id", &json!(task));
    let did = |list: &str, field: &str| entry.as_ref().is_some_and(|t| find(&t[list], field, &me).is_some());
    let grant = find(&view["grants"], "id", &json!(format!("{name}-grant")));
    let session = find(&view["sessions"], "id", &me).unwrap();
    let assigned = view["threads"].as_array().unwrap().iter().any(|t| t["session"] == me && t["target"] == json!({"kind":"task","id":task}));
    let live_grant = grant.as_ref().is_some_and(|g| {
        g["revoked_at"].is_null()
            && g["issuer"] == "administration"
            && g["scope"] == json!({"kind":"target","key":format!("task:{task}")})
            && g["capabilities"] == json!(["work"])
    });
    let mut expected = json!({
        "grant": grant.is_some(),
        "taken": did("sorties", "owner"),
        "reported": did("reports", "actor"),
        "assigned": assigned,
        "routed": live_grant && assigned,
        "phase": entry.as_ref().map(|t| t["state"]["phase"].clone()).unwrap_or(Value::Null),
        "provider_session": session["provider_session"],
    });
    if let Some(t) = entry.filter(|t| t["state"]["phase"] == "running")
        && let Some(take) = find(&t["sorties"], "id", &t["current_sortie"])
        && take["owner"] == me
    {
        expected["engine"] = session["engine"].clone();
        expected["sortie"] = take;
        // These Codex takes have had no native observation yet.
        expected["idle"] = json!({"finished":0,"stage":null});
    }
    assert_eq!(facts, expected, "the compact reply must describe only this worker");
    facts
}

#[path = "queue_pass_peer.rs"]
mod queue_pass_peer;
