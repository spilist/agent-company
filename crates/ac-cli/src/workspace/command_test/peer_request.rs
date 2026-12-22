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
    let legacy = super::hook_request(&w, "hook-replies", "worker-b", "fixture-worker-b");
    assert_eq!(legacy["owed"].as_array().unwrap().len(), 1);
    assert_eq!(legacy["owed"][0]["comment"], "intent");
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
    assert_eq!(
        w.show()["wiki"]["owed"],
        json!([]),
        "Peer resolution cannot complete the commander’s thread"
    );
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

#[test]
fn assigning_the_requester_moves_only_the_commander_debt() {
    use crate::delivery::{Overlord, pane};
    let mut w = Workspace::new();
    w.stop();
    let stand = Overlord::start(&w, vec![]);
    w.start();
    let thread = start(&w);
    let request = json!({"operation":"comment","thread":thread,"body":"Check the release.","request_reply":true});
    w.reject("self-request", "worker-a", request.clone());
    w.reject("human-request", "commander", request.clone());
    w.apply("peer", "worker-b", request.clone());
    let generation = || w.show()["threads"][0]["generation"].clone();
    let assign = |session: &str| json!({"operation":"assign","thread":thread,"generation":generation(),"session":session,"reason":"Work on the release."});
    let check = |owner: &str| {
        let view = w.show();
        let owed = view["owed_replies"].as_array().unwrap();
        for (comment, session) in [("intent", owner), ("peer", "worker-a")] {
            assert!(
                owed.iter()
                    .any(|row| row["comment"] == comment && row["session"] == session),
                "{owed:?}"
            );
        }
    };
    w.apply("delegate", "worker-a", assign("worker-b"));
    check("worker-b");
    w.apply("return","worker-a",json!({"operation":"return_thread","thread":thread,"generation":generation(),"session":"worker-b"}));
    check("worker-a");

    let digest = w.show()["comments"][0]["source"]["snapshot"].clone();
    w.apply(
        "read",
        "worker-a",
        json!({"operation":"acknowledge","thread":thread,"comment":"intent","digest":digest}),
    );
    say(&w, "worker-a", &thread, "answered");
    let view = w.show();
    assert_eq!(view["owed_replies"].as_array().unwrap().len(), 1);
    assert_eq!(view["owed_replies"][0]["comment"], "peer");
    super::age_reply(&w, "peer");
    super::quiet(
        &w,
        "PreToolUse",
        json!({"session_id":"fixture-worker-a","tool_name":"Read"}),
        "an overdue peer request still allows investigation",
    );
    assert_eq!(w.show()["owed_replies"][0]["comment"], "peer");
    w.apply("direct", "worker-a", assign("worker-a"));
    w.reject("not-main-route", "worker-b", request);
    stand.set(vec![pane(
        "%1",
        "codex",
        "fixture-worker-a",
        "idle",
        json!({}),
    )]);
    let nudge = stand.post(200, 0);
    let text = nudge["text"].as_str().unwrap();
    assert!(
        text.contains("Peer request from worker-b") && text.contains("reply --to"),
        "{text}"
    );
    w.apply("resolve-peer","worker-a",json!({"operation":"resolve_reply","thread":thread,"source":"peer","digest":view["owed_replies"][0]["digest"],"reason":"Checked."}));
    w.apply("again", "worker-a", assign("worker-b"));
    let peer = || {
        w.show()["owed_replies"]
            .as_array()
            .unwrap()
            .iter()
            .find(|row| row["comment"] == "peer")
            .cloned()
    };
    assert!(peer().is_none());
    w.apply("amend","worker-b",json!({"operation":"amend","thread":thread,"comment":"peer","body":"Check the second release."}));
    let reopened = peer().unwrap();
    assert_eq!(reopened["session"], "worker-a");
    success(
        Command::new(env!("CARGO_BIN_EXE_ac"))
            .args([
                "workspace",
                "reply",
                "--to",
                &thread,
                "peer",
                reopened["digest"].as_str().unwrap(),
                "Checked both.",
            ])
            .env("XDG_RUNTIME_DIR", w.directory.path().join("run"))
            .env_remove("AC_WORKSPACE_ENDPOINT")
            .env_remove("AC_SESSION_CREDENTIAL")
            .output()
            .unwrap(),
    );
    assert!(peer().is_none());
}

#[path = "reply_fresh.rs"]
#[rustfmt::skip]
mod reply_fresh;

#[path = "owed_hook.rs"]
mod owed_hook;

#[path = "peer_decline.rs"]
mod peer_decline;

#[path = "reply_settle.rs"]
mod reply_settle;
