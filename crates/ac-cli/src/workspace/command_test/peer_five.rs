use super::super::super::delivery::pane;
use super::{MAIN, Peer, TASK, controller, routes, switch};
use serde_json::{Value, json};
use std::{fs, process::Command};

#[test]
fn omitted_clis_leave_the_ready_peer_worker_to_take_report_and_exit() {
    let w = controller(&["fixture"], &[]);
    let peer = Peer::new(&w);
    let config = peer.root.join("home/.config/agent-company");
    fs::create_dir_all(&config).unwrap();
    fs::write(
        config.join("worker-agents.json"),
        json!([
            {"agent":"opencode","account":"go:1a40d318853e04e906f7","enabled":false},
            {"agent":"codex","account":"codex:1a40d318853e04e906f7","enabled":true},
            {"agent":"claude","account":"claude:off","enabled":false},
            {"agent":"pi","account":"opengateway:off","enabled":false},
            {"agent":"agy","account":"google:off","enabled":false}
        ])
        .to_string(),
    )
    .unwrap();
    peer.stand.set(vec![peer.shell()]);
    switch(&w, "on", true, &[], 0);
    let started = peer.step(&w)["reserve"].clone();
    assert_eq!(
        (
            started["act"].clone(),
            started["task"].clone(),
            started["agent"].clone()
        ),
        (json!("started"), json!(TASK), json!("codex")),
        "{started}"
    );
    let name = started["name"].as_str().unwrap().to_owned();
    let files = peer.slot().join("tree/.worker/.ac");
    let kept = peer
        .store
        .canonicalize()
        .unwrap()
        .join(format!("credentials/{name}.key"));
    fs::write(files.join("agent"), "123").unwrap();
    let running = |state: &str, finished: Value| {
        pane(
            "%5",
            "codex",
            "native-five",
            state,
            json!({"pid":123,"started":6,"cwd":peer.slot(),"task":{"finished_at":finished}}),
        )
    };
    peer.stand.set(vec![running("running", Value::Null)]);
    assert_eq!(peer.follow(&w)["act"], "register");
    assert!(kept.exists());
    let assigned = w.show()["threads"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["target"] == json!({"kind":"task","id":TASK}))
        .unwrap()
        .clone();
    w.apply(
        "peer-take",
        &name,
        json!({"operation":"take","task":TASK,"expected":assigned["basis"]["task"]["expected"]}),
    );
    let sortie = w.show()["journal"]["tasks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == TASK)
        .unwrap()["current_sortie"]
        .clone();
    w.apply(
        "peer-report",
        &name,
        json!({"operation":"report","task":TASK,"expected":w.basis_for(TASK),"sortie":sortie,"summary":"A ready peer worker.","evidence":[{"reference":"fixture","observation":"Reported from the peer with omitted CLIs present"}]}),
    );
    peer.stand.set(vec![running("idle", json!(1))]);
    assert_eq!(peer.follow(&w)["act"], "exit");
    peer.stand.set(vec![peer.shell()]);
    assert_eq!(peer.follow(&w)["act"], "close");
    peer.stand.set(vec![]);
    let released = peer.step(&w);
    assert_eq!(released["workers"][0]["act"], "release", "{released}");
    let view = w.show();
    let task = view["journal"]["tasks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == TASK)
        .unwrap()
        .clone();
    assert_eq!(task["state"]["phase"], "reported");
    assert_eq!(task["reports"][0]["actor"], name);
    assert_eq!(
        view["threads"]
            .as_array()
            .unwrap()
            .iter()
            .find(|t| t["target"] == json!({"kind":"task","id":TASK}))
            .unwrap()["session"],
        MAIN
    );
    assert!(!kept.exists() && !w.credential(&name).exists());
    let slots: Value = serde_json::from_slice(
        &Command::new(env!("CARGO_BIN_EXE_ac"))
            .args(["slot", "list"])
            .env("AC_SLOTS", peer.root.join("slots"))
            .output()
            .unwrap()
            .stdout,
    )
    .unwrap();
    assert!(
        slots["slots"]
            .as_array()
            .unwrap()
            .iter()
            .all(|s| s["owner"].is_null()),
        "{slots}"
    );
    let shown = routes::machine(&w, "codex");
    assert_eq!(shown["off"], false);
    assert_eq!(shown["last"]["seat_start"], json!(true), "a finished start keeps its delivery");
}
