use crate::{Workspace, conversation::start, success};
use serde_json::{Value, json};
use std::process::Command;

fn send(w: &Workspace, actor: &str, key: &str, args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_ac"))
        .arg("workspace")
        .args(args)
        .env("AC_WORKSPACE_ENDPOINT", &w.endpoint)
        .env("AC_SESSION_CREDENTIAL", w.credential(actor))
        .env("AC_REPLY_KEY", key)
        .output()
        .unwrap()
}
fn owed(view: &Value, comment: &str) -> Option<Value> {
    view["owed_replies"]
        .as_array()
        .unwrap()
        .iter()
        .find(|o| o["comment"] == comment)
        .cloned()
}
fn outcomes(view: &Value, source: &str) -> Vec<Value> {
    view["message_outcomes"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|o| o["source"] == source)
        .cloned()
        .collect()
}

#[test]
fn a_peer_request_decline_records_its_reason_and_settles_only_the_exact_digest() {
    let w = Workspace::new();
    let thread = start(&w);
    success(send(
        &w,
        "worker-b",
        "peer-req",
        &["reply", "--request", &thread, "Check the rollout."],
    ));
    let view = w.show();
    let request = owed(&view, "peer-req").expect("peer request is owed to main");
    let digest = request["digest"].as_str().unwrap().to_owned();
    let decline = |key: &str, digest: &str, reason: &str, body: &str| {
        send(
            &w,
            "worker-a",
            key,
            &[
                "reply",
                "--decline",
                &thread,
                "peer-req",
                digest,
                reason,
                body,
            ],
        )
    };
    let receipt = success(decline(
        "peer-decline",
        &digest,
        "Not applicable.",
        "Cannot do this.",
    ));
    let view = w.show();
    assert!(owed(&view, "peer-req").is_none());
    let linked = outcomes(&view, "peer-req");
    assert_eq!(linked.len(), 1);
    assert_eq!(linked[0]["kind"], "declined");
    assert_eq!(linked[0]["reason"], "Not applicable.");
    assert_eq!(linked[0]["reference"], "peer-decline");
    assert_eq!(linked[0]["digest"], digest);
    assert_eq!(
        success(decline(
            "peer-decline",
            &digest,
            "Not applicable.",
            "Cannot do this."
        )),
        receipt
    );
    w.apply("peer-edit", "worker-b", json!({"operation":"amend","thread":thread,"comment":"peer-req","body":"Check the rollout in production."}));
    let view = w.show();
    let edited = owed(&view, "peer-req").expect("an amendment reopens the peer request");
    let edited_digest = edited["digest"].as_str().unwrap().to_owned();
    assert_ne!(edited_digest, digest);
    let stale = decline(
        "peer-decline-stale",
        &digest,
        "Old text.",
        "Answered the older text only.",
    );
    assert_eq!(stale.status.code(), Some(2));
    assert!(
        w.show()["comments"]
            .as_array()
            .unwrap()
            .iter()
            .all(|c| c["id"] != "peer-decline-stale")
    );
    assert_eq!(
        owed(&w.show(), "peer-req").unwrap()["digest"],
        edited_digest
    );
    assert_eq!(
        outcomes(&w.show(), "peer-req").len(),
        1,
        "a stale decline does not link a new outcome"
    );
    let blank = decline("peer-decline-blank", &edited_digest, "   ", "No reason.");
    assert_eq!(blank.status.code(), Some(2));
    assert!(
        w.show()["comments"]
            .as_array()
            .unwrap()
            .iter()
            .all(|c| c["id"] != "peer-decline-blank")
    );
    assert!(owed(&w.show(), "peer-req").is_some());
    success(decline(
        "peer-decline-current",
        &edited_digest,
        "Out of scope.",
        "Declined the correction.",
    ));
    assert!(owed(&w.show(), "peer-req").is_none());
    assert_eq!(outcomes(&w.show(), "peer-req").len(), 2);
    w.apply("peer-edit-2", "worker-b", json!({"operation":"amend","thread":thread,"comment":"peer-req","body":"Check production with the fallback."}));
    assert!(
        owed(&w.show(), "peer-req").is_some(),
        "a later amendment reopens a declined peer request"
    );
}

#[test]
fn digestless_or_unowned_peer_outcomes_and_reason_only_notes_are_refused() {
    let w = Workspace::new();
    let thread = start(&w);
    success(send(
        &w,
        "worker-b",
        "peer-req",
        &["reply", "--request", &thread, "Check the rollout."],
    ));
    let digest = owed(&w.show(), "peer-req").unwrap()["digest"]
        .as_str()
        .unwrap()
        .to_owned();
    w.reject("peer-digestless-decline", "worker-a", json!({"operation":"comment","thread":thread,"body":"Declined without a digest.","in_reply_to":"peer-req","outcome":"declined","reason":"No digest."}));
    assert!(owed(&w.show(), "peer-req").is_some());
    assert!(outcomes(&w.show(), "peer-req").is_empty());
    w.reject("reason-only", "worker-a", json!({"operation":"comment","thread":thread,"body":"A plain note.","in_reply_to":"peer-req","reason":"No outcome."}));
    assert!(
        w.show()["comments"]
            .as_array()
            .unwrap()
            .iter()
            .all(|c| c["id"] != "reason-only")
    );
    w.reject("outcome-no-target", "worker-a", json!({"operation":"comment","thread":thread,"body":"An outcome with no target.","outcome":"declined","reason":"No target."}));
    w.reject("self-decline", "worker-b", json!({"operation":"comment","thread":thread,"body":"Declined by the requester.","in_reply_to":"peer-req","reply_digest":digest,"outcome":"declined","reason":"Self."}));
    assert!(owed(&w.show(), "peer-req").is_some());
    w.reject("legacy-peer-link", "worker-a", json!({"operation":"message_outcome","thread":thread,"source":"peer-req","kind":"declined","reference":"peer-req","reason":"Legacy link."}));
    assert!(outcomes(&w.show(), "peer-req").is_empty());
}

#[test]
fn a_peer_decline_by_main_after_reassignment_is_not_marked_unassigned() {
    let w = Workspace::new();
    let thread = start(&w);
    success(send(
        &w,
        "worker-b",
        "peer-req",
        &["reply", "--request", &thread, "Check the rollout."],
    ));
    let view = w.show();
    let peer = owed(&view, "peer-req").unwrap();
    let digest = peer["digest"].as_str().unwrap().to_owned();
    let generation = view["threads"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == thread)
        .unwrap()["generation"]
        .clone();
    w.apply("delegate", "worker-a", json!({"operation":"assign","thread":thread,"generation":generation,"session":"worker-b","reason":"Own the request."}));
    let view = w.show();
    assert_eq!(
        owed(&view, "peer-req").unwrap()["session"],
        "worker-a",
        "a peer request stays with the bound main after reassignment"
    );
    success(send(
        &w,
        "worker-a",
        "peer-decline",
        &[
            "reply",
            "--decline",
            &thread,
            "peer-req",
            &digest,
            "Not applicable.",
            "Cannot do this.",
        ],
    ));
    let view = w.show();
    assert!(owed(&view, "peer-req").is_none());
    let linked = outcomes(&view, "peer-req");
    assert_eq!(linked.len(), 1);
    assert!(
        linked[0]["unassigned"].is_null(),
        "main's peer decline is assigned even when the conversation moved: {}",
        linked[0]
    );
}
