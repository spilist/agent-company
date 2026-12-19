//! A host's own facts through the real binary: the controller's loop stores them, a restart keeps
//! them with their time, a person's declaration is read and never written, and a peer's survey
//! reaches the team through the operator import without inheriting another host's records.
use super::super::{
    delivery::{Overlord, until},
    success,
};
use super::Workspace;
use serde_json::{Value, json};
use std::{fs, process::Command, time::UNIX_EPOCH};

fn now() -> u64 {
    UNIX_EPOCH.elapsed().unwrap().as_millis() as u64
}

fn machines(w: &Workspace) -> Vec<Value> {
    w.show()["seat"]["machines"]
        .as_array()
        .cloned()
        .unwrap_or_default()
}

/// `ac worker survey` as an operator runs it on a peer, with that peer's own worker configuration
/// in CONFIG, where its declaration sits beside `agents.json`.
fn survey(w: &Workspace, config: &std::path::Path) -> Value {
    let root = w.directory.path();
    success(
        Command::new(env!("CARGO_BIN_EXE_ac"))
            .args(["worker", "survey"])
            .env("HOME", root)
            .env(
                "AC_OVERLORD",
                fs::read_to_string(root.join("overlord")).unwrap(),
            )
            .env("AC_WORKER_AGENTS", config.join("agents.json"))
            .output()
            .unwrap(),
    )
}

/// The Contract's operator refresh: keep the map, add the survey under the roster name only when
/// the survey names that host.
fn import(w: &Workspace, name: &str, survey: &Value) {
    let path = w.store.join("worker-peers.json");
    let mut peers: Value =
        fs::read_to_string(&path).map_or(json!({}), |text| serde_json::from_str(&text).unwrap());
    if survey["host"] == name {
        peers[name] = survey.clone();
    }
    fs::write(path, peers.to_string()).unwrap();
}

#[test]
fn machine_facts_survive_restart_reach_the_team_and_pass_nothing_to_a_new_host() {
    let mut w = Workspace::empty();
    let root = w.directory.path().to_owned();
    fs::write(root.join("agents.json"), "[]").unwrap();
    // A store copied from another machine, whose reading said portable and declared server.
    fs::create_dir_all(&w.store).unwrap();
    let copied = json!({"observed_at":now(),"mobility":"portable","power":"battery",
        "charging":false,"intent":"applied","server":true});
    fs::write(
        w.store.join("worker-local.json"),
        json!([{"host":"old-host","checked_at":now(),"agents":{},"machine":copied},[]]).to_string(),
    )
    .unwrap();
    let declaration = root.join("machine.json");
    let declared = json!({"host":"fixture","server":true}).to_string();
    fs::write(&declaration, &declared).unwrap();
    let _overlord = Overlord::start(&w, vec![]);
    w.start();

    // The loop's first reading replaces the copied one with this host's own facts.
    let local = until("the local machine facts", || {
        machines(&w)
            .into_iter()
            .find(|m| m["local"] == true && m["host"] == "fixture" && m["facts"].is_object())
    });
    let facts = &local["facts"];
    assert_eq!(facts["intent"], "applied");
    assert_eq!(facts["server"], true);
    assert_eq!(facts["fresh"], true);
    assert!(now() - facts["observed_at"].as_u64().unwrap() < 120_000);
    assert!(machines(&w).iter().all(|m| m["host"] != "old-host"));
    // The service and the operator's survey read the same hardware the same way.
    let own = survey(&w, &root)["machine"].clone();
    for field in ["mobility", "power", "charging", "intent", "server"] {
        assert_eq!(own[field], facts[field], "{field}");
    }
    let stored = fs::read_to_string(w.store.join("worker-local.json")).unwrap();
    assert!(!stored.contains(&root.display().to_string()));

    // A restart without Overlord runs no survey, so the stored reading is all the team sees.
    w.stop();
    fs::remove_file(root.join("overlord")).unwrap();
    w.start();
    let kept = machines(&w)
        .into_iter()
        .find(|m| m["local"] == true)
        .unwrap();
    assert_eq!(kept["facts"], local["facts"]);
    assert_eq!(fs::read_to_string(&declaration).unwrap(), declared);

    // The team reads peers through the operator import: the real survey of one peer, an older
    // peer whose survey has no facts, and a laptop as it reads itself: a server that moves, charging.
    fs::write(
        w.store.join("worker-local.json"),
        json!([{"host":"controller","checked_at":now(),"agents":{}},["fixture","old-peer","laptop"]])
            .to_string(),
    )
    .unwrap();
    fs::write(root.join("overlord"), "").unwrap();
    let peer_config = root.join("peer");
    fs::create_dir_all(&peer_config).unwrap();
    fs::write(peer_config.join("agents.json"), "[]").unwrap();
    fs::write(
        peer_config.join("machine.json"),
        json!({"host":"another-host","server":true}).to_string(),
    )
    .unwrap();
    w.stop();
    let peer = {
        let stand = Overlord::start(&w, vec![]);
        let reading = survey(&w, &peer_config);
        drop(stand);
        reading
    };
    fs::write(root.join("overlord"), "").unwrap();
    w.start();
    import(&w, "fixture", &peer);
    import(
        &w,
        "old-peer",
        &json!({"host":"old-peer","checked_at":now(),"agents":{}}),
    );
    let hour_ago = now() - 3_600_000;
    import(
        &w,
        "laptop",
        &json!({"host":"laptop","checked_at":hour_ago,"agents":{},
        "machine":{"observed_at":hour_ago,"mobility":"portable","power":"ac","charging":true,
            "intent":"applied","server":true}}),
    );
    let team = machines(&w);
    let host = |name: &str| team.iter().find(|m| m["host"] == name).unwrap().clone();
    // A declaration written for another host is shown as ignored and passes nothing on.
    assert_eq!(host("fixture")["facts"]["intent"], "ignored");
    assert_eq!(host("fixture")["facts"]["server"], Value::Null);
    assert_eq!(host("fixture")["facts"]["mobility"], own["mobility"]);
    assert_eq!(host("old-peer")["facts"], Value::Null);
    assert!(host("old-peer")["fresh"] == true);
    // Being a server and charging on AC do not make the laptop stay, and an hour-old reading is stale.
    let laptop = host("laptop")["facts"].clone();
    assert_eq!(
        (
            laptop["mobility"].clone(),
            laptop["server"].clone(),
            laptop["charging"].clone(),
            laptop["fresh"].clone()
        ),
        (json!("portable"), json!(true), json!(true), json!(false))
    );
}
