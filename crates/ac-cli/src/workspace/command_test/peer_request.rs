use super::{Workspace, hook, said};
use crate::{
    conversation::{binding, start},
    delivery::{delivery_relief::key, say},
    success,
};
use serde_json::{Value, json};
use std::process::Command;

#[test]
fn peer_requests_survive_receipt_and_handoff_without_displacing_commander_input() {
    let w = Workspace::new();
    let thread = start(&w);
    w.apply("register-c","commander",json!({"operation":"register","session":"worker-c","engine":"codex","provider_session":"fixture-c","label":"worker-c"}));
    key(&w, "worker-c");
    let send = |actor: &str, id: &str, args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_ac"))
            .arg("workspace")
            .args(args)
            .env("AC_WORKSPACE_ENDPOINT", &w.endpoint)
            .env("AC_SESSION_CREDENTIAL", w.credential(actor))
            .env("AC_REPLY_KEY", id)
            .output()
            .unwrap()
    };
    let pending = |id: &str| {
        w.show()["owed_replies"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["comment"] == id)
            .unwrap()
            .clone()
    };
    let request = |id: &str, body: &str| {
        success(send("worker-c", id, &["reply", "--request", &thread, body]));
        pending(id)
    };
    let first = request("peer-one", "Check the rollout.");
    assert_eq!(first["actor"], "worker-c");
    assert_eq!(first["session"], "worker-a");
    w.apply("read","worker-a",json!({"operation":"acknowledge","thread":thread,"comment":"peer-one","digest":first["digest"]}));
    let second = request("peer-two", "Check the fallback.");
    say(&w, "worker-c", &thread, "progress");
    w.apply("handoff", "worker-b", binding(1, "worker-b"));
    let owed = &w.show()["owed_replies"];
    let rows = owed.as_array().unwrap();
    assert_eq!(rows.len(), 3, "{owed}");
    assert!(rows.iter().all(|row| row["session"] == "worker-b"));
    let stopped: Value = serde_json::from_str(&said(hook(
        &w,
        "Stop",
        json!({"session_id":"fixture-worker-b"}),
    )))
    .unwrap();
    assert_eq!(stopped["decision"], "block");
    let reason = stopped["reason"].as_str().unwrap();
    assert!(
        reason.contains("Peer request from worker-c") && reason.contains("Check the rollout."),
        "{reason}"
    );
    let digest = first["digest"].as_str().unwrap();
    success(send(
        "worker-b",
        "done",
        &["resolve", &thread, "peer-one", digest, "Already verified."],
    ));
    assert_eq!(pending("peer-two")["digest"], second["digest"]);
    w.apply("edit", "worker-c", json!({"operation":"amend","thread":thread,"comment":"peer-two","body":"Check the fallback in production."}));
    let reply = |digest: &str| {
        let args = ["reply", "--to", &thread, "peer-two", digest, "Verified."];
        send("worker-b", "answer", &args)
    };
    assert_eq!(
        reply(second["digest"].as_str().unwrap()).status.code(),
        Some(2)
    );
    let edited = pending("peer-two");
    success(reply(edited["digest"].as_str().unwrap()));
    let view = w.show();
    assert_eq!(view["owed_replies"].as_array().unwrap().len(), 1);
    assert_eq!(view["owed_replies"][0]["comment"], "intent");
    assert_eq!(view["message_outcomes"][1]["source"], "peer-two");
    assert_eq!(view["message_outcomes"][1]["reference"], "answer");
}
