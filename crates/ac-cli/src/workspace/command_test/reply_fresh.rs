use crate::{
    Workspace, conversation::{binding, start}, success,
};
use serde_json::{json, Value};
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
fn reply(w: &Workspace, actor: &str, key: &str, thread: &str, source: &str, digest: &str, text: &str) -> std::process::Output {
    send(w, actor, key, &["reply", "--to", thread, source, digest, text])
}
fn owed(view: &Value, comment: &str) -> Option<Value> {
    view["owed_replies"].as_array().unwrap().iter().find(|o| o["comment"] == comment).cloned()
}
fn instruction(view: &Value, id: &str) -> Value {
    view["main_brief"]["instructions"].as_array().unwrap().iter().find(|i| i["id"] == id).unwrap().clone()
}
fn outcomes(view: &Value, source: &str) -> Vec<Value> {
    view["message_outcomes"].as_array().unwrap().iter().filter(|o| o["source"] == source).cloned().collect()
}

#[test]
fn a_stale_commander_reply_links_its_read_version_and_leaves_the_latest_text_owed() {
    let w = Workspace::new();
    let thread = start(&w);
    let initial = w.show();
    let first = owed(&initial, "intent").unwrap();
    let d0 = first["digest"].as_str().unwrap().to_owned();
    w.apply("phone-edit", "commander", json!({"operation":"amend","thread":thread,"comment":"intent","body":"Corrected request."}));
    let amended = w.show();
    let corrected = owed(&amended, "intent").unwrap();
    let d1 = corrected["digest"].as_str().unwrap().to_owned();
    assert_ne!(d0, d1);
    assert_eq!(amended["comments"][0]["body"], "Corrected request.");
    assert_eq!(amended["comments"][0]["amended"]["original"], first["body"]);
    assert_eq!(corrected["body"], "Corrected request.");
    let comments = amended["comments"].as_array().unwrap().len();
    let stale = reply(&w, "worker-a", "stale-reply", &thread, "intent", &d0, "Answer for the original text.");
    let receipt = success(stale);
    let view = w.show();
    assert_eq!(view["comments"].as_array().unwrap().len(), comments + 1);
    let reply_row = view["comments"].as_array().unwrap().last().unwrap().clone();
    assert_eq!(reply_row["id"], "stale-reply");
    assert_eq!(reply_row["in_reply_to"], "intent");
    assert_eq!(reply_row["reply_digest"], d0);
    assert_eq!(owed(&view, "intent").unwrap()["digest"], d1);
    let linked = outcomes(&view, "intent");
    assert_eq!(linked.len(), 1);
    assert_eq!(linked[0]["kind"], "answered");
    assert_eq!(linked[0]["digest"], d0);
    let replay = success(reply(&w, "worker-a", "stale-reply", &thread, "intent", &d0, "Answer for the original text."));
    assert_eq!(replay, receipt, "same-key retry replays the identical receipt");
    assert_eq!(w.show()["comments"].as_array().unwrap().len(), comments + 1);
    assert_eq!(outcomes(&w.show(), "intent").len(), 1);
    let bad = reply(&w, "worker-a", "bad-version", &thread, "intent", &"0".repeat(64), "Bogus version.");
    assert_eq!(bad.status.code(), Some(2));
    assert!(!String::from_utf8_lossy(&bad.stderr).contains("AC_REPLY_KEY"));
    assert!(w.show()["comments"].as_array().unwrap().iter().all(|c| c["id"] != "bad-version"));
    assert!(owed(&w.show(), "intent").is_some());
    let current = success(reply(&w, "worker-a", "current-reply", &thread, "intent", &d1, "Answer for the corrected text."));
    let view = w.show();
    assert!(owed(&view, "intent").is_none());
    assert_eq!(outcomes(&view, "intent").len(), 2);
    assert_eq!(outcomes(&view, "intent")[1]["digest"], d1);
    assert_eq!(success(reply(&w, "worker-a", "current-reply", &thread, "intent", &d1, "Answer for the corrected text.")), current);
    assert_eq!(w.show()["comments"].as_array().unwrap().len(), comments + 2);
    w.apply("phone-edit-2", "commander", json!({"operation":"amend","thread":thread,"comment":"intent","body":"Corrected again."}));
    let reopened = w.show();
    let d2 = owed(&reopened, "intent").unwrap()["digest"].as_str().unwrap().to_owned();
    assert_ne!(d1, d2);
    assert_eq!(success(reply(&w, "worker-a", "current-reply", &thread, "intent", &d1, "Answer for the corrected text.")), current);
    assert_eq!(owed(&w.show(), "intent").unwrap()["digest"], d2);
    assert_eq!(outcomes(&w.show(), "intent").len(), 2);
}

#[test]
fn a_follow_up_and_a_later_amendment_of_an_older_message_both_keep_their_own_debt() {
    let w = Workspace::new();
    let thread = start(&w);
    let first = owed(&w.show(), "intent").unwrap();
    let d0 = first["digest"].as_str().unwrap().to_owned();
    w.apply("follow-up", "commander", json!({"operation":"comment","thread":thread,"body":"Separate follow-up."}));
    let view = w.show();
    assert_eq!(view["owed_replies"].as_array().unwrap().len(), 1);
    let second = owed(&view, "follow-up").unwrap();
    let m2 = second["digest"].as_str().unwrap().to_owned();
    w.apply("m2-resolve", "worker-a", json!({"operation":"resolve_reply","thread":thread,"source":"follow-up","digest":m2,"reason":"Follow-up resolved."}));
    assert!(w.show()["owed_replies"].as_array().unwrap().is_empty());
    w.apply("late-m1-edit", "commander", json!({"operation":"amend","thread":thread,"comment":"intent","body":"Original request corrected after follow-up."}));
    let view = w.show();
    let amended = owed(&view, "intent").expect("an amendment after the latest message is owed");
    let d1 = amended["digest"].as_str().unwrap().to_owned();
    assert_ne!(d0, d1);
    assert!(owed(&view, "follow-up").is_none());
    success(reply(&w, "worker-a", "m1-old-answer", &thread, "intent", &d0, "Old original answer."));
    let view = w.show();
    assert_eq!(owed(&view, "intent").unwrap()["digest"], d1);
    assert_eq!(outcomes(&view, "intent").last().unwrap()["digest"], d0);
    w.apply("resolve-m1", "worker-a", json!({"operation":"resolve_reply","thread":thread,"source":"intent","digest":d1,"reason":"Resolved corrected original."}));
    assert!(owed(&w.show(), "intent").is_none());
    assert!(w.show()["wiki"]["owed"].as_array().unwrap().iter().any(|o| o["thread"] == thread));
    w.apply("amend-after-follow", "commander", json!({"operation":"amend","thread":thread,"comment":"intent","body":"Amended again after follow-up."}));
    let reopened = w.show();
    assert!(!reopened["wiki"]["owed"].as_array().unwrap().iter().any(|o| o["thread"] == thread), "older amended after follow-up reopens wiki completion");
    assert_ne!(owed(&reopened, "intent").unwrap()["digest"], d1);

    let w2 = Workspace::new();
    let t2 = start(&w2);
    w2.apply("before-follow", "commander", json!({"operation":"amend","thread":t2,"comment":"intent","body":"Corrected before the follow-up."}));
    w2.apply("follow", "commander", json!({"operation":"comment","thread":t2,"body":"Later follow-up."}));
    let view = w2.show();
    let owed_rows = view["owed_replies"].as_array().unwrap();
    assert_eq!(owed_rows.len(), 1);
    assert_eq!(owed_rows[0]["comment"], "follow");
    assert!(owed(&view, "intent").is_none(), "an amendment requested before a follow-up does not reopen the older message");
}

#[test]
fn plain_and_legacy_outcomes_cannot_settle_a_corrected_message_without_exact_evidence() {
    let w = Workspace::new();
    let thread = start(&w);
    let d0 = w.show()["comments"][0]["source"]["snapshot"].as_str().unwrap().to_owned();
    w.apply("legacy-plain", "worker-a", json!({"operation":"comment","thread":thread,"body":"Legacy plain answer."}));
    assert!(w.show()["owed_replies"].as_array().unwrap().is_empty(), "single unamended commander message keeps legacy plain clearing");
    w.apply("edit", "commander", json!({"operation":"amend","thread":thread,"comment":"intent","body":"Corrected once."}));
    let d1 = owed(&w.show(), "intent").unwrap()["digest"].as_str().unwrap().to_owned();
    w.apply("peer-plain", "worker-b", json!({"operation":"comment","thread":thread,"body":"Another session cannot answer for main."}));
    assert_eq!(owed(&w.show(), "intent").unwrap()["digest"], d1);
    w.apply("stale-plain", "worker-a", json!({"operation":"comment","thread":thread,"body":"Plain reply after the correction."}));
    let view = w.show();
    assert_eq!(owed(&view, "intent").unwrap()["digest"], d1);
    assert_eq!(instruction(&view, "intent")["standing"], "valid");
    w.apply("legacy-decline", "worker-a", json!({"operation":"message_outcome","thread":thread,"source":"intent","kind":"declined","reference":"stale-plain","reason":"Legacy digestless decline."}));
    let view = w.show();
    assert_eq!(owed(&view, "intent").unwrap()["digest"], d1);
    assert_eq!(instruction(&view, "intent")["standing"], "valid", "a digestless decline does not supersede corrected text");
    success(send(&w, "worker-a", "stale-decline", &["reply", "--decline", &thread, "intent", &d0, "Wrong version reason", "Declined the earlier text."]));
    let stale_view = w.show();
    assert_eq!(owed(&stale_view, "intent").unwrap()["digest"], d1, "a stale decline links only its read version");
    assert_eq!(outcomes(&stale_view, "intent").last().unwrap()["digest"], d0);
    assert_eq!(instruction(&stale_view, "intent")["standing"], "valid", "a stale decline does not supersede corrected text");
    let bad_decline = send(&w, "worker-a", "bad-decline", &["reply", "--decline", &thread, "intent", &"0".repeat(64), "Bad.", "Wrong version."]);
    assert_eq!(bad_decline.status.code(), Some(2));
    assert!(w.show()["comments"].as_array().unwrap().iter().all(|c| c["id"] != "bad-decline"));
    let declined = send(&w, "worker-a", "good-decline", &["reply", "--decline", &thread, "intent", &d1, "Scope unavailable.", "I cannot do this."]);
    let receipt = success(declined);
    let view = w.show();
    assert!(owed(&view, "intent").is_none());
    assert_eq!(instruction(&view, "intent")["standing"], "superseded");
    assert_eq!(outcomes(&view, "intent").last().unwrap()["kind"], "declined");
    assert_eq!(outcomes(&view, "intent").last().unwrap()["digest"], d1);
    assert_eq!(outcomes(&view, "intent").len(), 3);
    assert_eq!(success(send(&w, "worker-a", "good-decline", &["reply", "--decline", &thread, "intent", &d1, "Scope unavailable.", "I cannot do this."])), receipt);
    w.apply("edit-2", "commander", json!({"operation":"amend","thread":thread,"comment":"intent","body":"Corrected twice."}));
    let d2 = owed(&w.show(), "intent").unwrap()["digest"].as_str().unwrap().to_owned();
    w.apply("stale-plain-2", "worker-a", json!({"operation":"comment","thread":thread,"body":"Plain reply before reading the second correction."}));
    w.apply("read-d2", "worker-a", json!({"operation":"acknowledge","thread":thread,"comment":"intent","digest":d2}));
    assert_eq!(owed(&w.show(), "intent").unwrap()["digest"], d2, "a later hand acknowledgement cannot retroactively clear an earlier plain reply");
    w.apply("after-read", "worker-a", json!({"operation":"comment","thread":thread,"body":"Plain reply after reading the second correction."}));
    assert_eq!(owed(&w.show(), "intent").unwrap()["digest"], d2, "another client's acknowledgement cannot attach an untargeted draft to the corrected text");
    success(reply(&w, "worker-a", "exact-d2", &thread, "intent", &d2, "Answer for the exact second correction."));
    assert!(owed(&w.show(), "intent").is_none());
}

#[test]
fn another_clients_read_of_a_correction_cannot_settle_a_stale_plain_draft() {
    let w = Workspace::new();
    let thread = start(&w);
    let original = w.show()["comments"][0]["source"]["snapshot"].as_str().unwrap().to_owned();
    w.apply("other-device-edit", "commander", json!({"operation":"amend","thread":thread,"comment":"intent","body":"Corrected on another device."}));
    let corrected = owed(&w.show(), "intent").unwrap();
    let d1 = corrected["digest"].as_str().unwrap().to_owned();
    assert_ne!(original, d1);
    w.apply("other-client-read", "worker-a", json!({"operation":"acknowledge","thread":thread,"comment":"intent","digest":d1}));
    w.apply("stale-draft-saved", "worker-a", json!({"operation":"comment","thread":thread,"body":"Draft composed against the original text."}));
    let view = w.show();
    let still = owed(&view, "intent").expect("a plain draft carries no version to link it to the correction");
    assert_eq!(still["digest"], d1);
    assert_eq!(still["body"], "Corrected on another device.");
    assert!(outcomes(&view, "intent").is_empty());
    success(reply(&w, "worker-a", "answer-corrected", &thread, "intent", &d1, "Answer for the corrected text."));
    assert!(owed(&w.show(), "intent").is_none());
}

#[test]
fn relief_first_read_keeps_the_amended_original_and_reopens_only_the_exact_latest_debt() {
    let w = Workspace::new();
    let thread = start(&w);
    let original = w.show()["comments"][0].clone();
    let d0 = original["source"]["snapshot"].as_str().unwrap().to_owned();
    w.apply("other-device", "commander", json!({"operation":"amend","thread":thread,"comment":"intent","body":"Relief corrected text."}));
    let d1 = owed(&w.show(), "intent").unwrap()["digest"].as_str().unwrap().to_owned();
    success(reply(&w, "worker-a", "old-main-answer", &thread, "intent", &d0, "Old main answered the original."));
    w.apply("bind-b", "worker-b", binding(1, "worker-b"));
    w.reject("former-main-outcome", "worker-a", json!({"operation":"message_outcome","thread":thread,"source":"intent","kind":"declined","reference":"old-main-answer","reason":"Former main cannot alter after relief."}));
    let view = w.show();
    assert_eq!(view["main_brief"]["main_session"], "worker-b");
    let message = &view["comments"][0];
    assert_eq!(message["body"], "Relief corrected text.");
    assert_eq!(message["amended"]["original"], original["body"]);
    assert_eq!(message["amended"]["digest"], d1);
    assert_eq!(message["source"]["snapshot"], d0);
    let latest = owed(&view, "intent").unwrap();
    assert_eq!(latest["session"], "worker-b");
    assert_eq!(latest["digest"], d1);
    assert_eq!(latest["body"], "Relief corrected text.");
    let brief = instruction(&view, "intent");
    assert_eq!(brief["body"], "Relief corrected text.");
    assert_eq!(brief["digest"], d1);
    assert_eq!(brief["standing"], "valid");
    assert_eq!(outcomes(&view, "intent")[0]["digest"], d0, "old answer remains linked only to its read text");
    let reply_row = view["comments"].as_array().unwrap().iter().find(|c| c["id"] == "old-main-answer").unwrap();
    assert_eq!(reply_row["reply_digest"], d0);
    assert_eq!(reply_row["in_reply_to"], "intent");
    let resolved = w.apply("resolve-old", "worker-b", json!({"operation":"resolve_reply","thread":thread,"source":"intent","digest":d1,"reason":"Resolved for the corrected text."}));
    assert_eq!(resolved["result"]["digest"], d1);
    assert!(owed(&w.show(), "intent").is_none());
    let wiki = w.show();
    assert!(wiki["wiki"]["owed"].as_array().unwrap().iter().any(|o| o["thread"] == thread), "exact resolution makes the thread owe a conclusion");
    w.apply("edit-again", "commander", json!({"operation":"amend","thread":thread,"comment":"intent","body":"Another corrected text."}));
    let amended_again = w.show();
    assert!(!amended_again["wiki"]["owed"].as_array().unwrap().iter().any(|o| o["thread"] == thread), "an amendment reopens the resolved text");
    assert_eq!(outcomes(&amended_again, "intent").last().unwrap()["digest"], d1);
    let d2 = owed(&amended_again, "intent").unwrap()["digest"].as_str().unwrap().to_owned();
    w.apply("resolve-d2", "worker-b", json!({"operation":"resolve_reply","thread":thread,"source":"intent","digest":d2,"reason":"Resolved again."}));
    assert!(w.show()["wiki"]["owed"].as_array().unwrap().iter().any(|o| o["thread"] == thread));
    w.apply("follow-up", "commander", json!({"operation":"comment","thread":thread,"body":"A newer request after resolution."}));
    let after = w.show();
    assert!(!after["wiki"]["owed"].as_array().unwrap().iter().any(|o| o["thread"] == thread), "a newer follow-up reopens the unresolved state");
    assert_eq!(owed(&after, "follow-up").unwrap()["session"], "worker-b");
}

#[test]
fn another_author_cannot_amend_or_impersonate_the_commander_source() {
    let w = Workspace::new();
    let thread = start(&w);
    let original = w.show()["comments"][0]["body"].clone();
    w.reject("foreign-edit", "worker-b", json!({"operation":"amend","thread":thread,"comment":"intent","body":"Hijacked words."}));
    let view = w.show();
    assert_eq!(view["comments"][0]["body"], original);
    assert!(!view["comments"].as_array().unwrap().iter().any(|c| c["body"] == "Hijacked words."));
    let d0 = owed(&view, "intent").unwrap()["digest"].as_str().unwrap().to_owned();
    w.apply("peer-echo", "worker-b", json!({"operation":"comment","thread":thread,"body":"Same words as the commander request."}));
    assert_eq!(owed(&w.show(), "intent").unwrap()["digest"], d0);
    w.reject("peer-outcome", "worker-b", json!({"operation":"message_outcome","thread":thread,"source":"intent","kind":"declined","reference":"peer-echo","reason":"Peer cannot decline for main."}));
    w.reject("peer-reply-outcome", "worker-b", json!({"operation":"comment","thread":thread,"body":"Peer declined.","in_reply_to":"intent","outcome":"declined","reason":"Peer cannot decline for main."}));
    let view = w.show();
    assert_eq!(instruction(&view, "intent")["standing"], "valid");
    assert!(outcomes(&view, "intent").is_empty());
    let peer_reply = reply(&w, "worker-b", "peer-cannot-answer", &thread, "intent", &d0, "Peer answer.");
    assert_eq!(peer_reply.status.code(), Some(2), "only the conversation's assigned session may answer");
    assert!(owed(&w.show(), "intent").is_some());
}

#[test]
fn a_plain_reply_needs_one_target_when_written_even_after_a_later_exact_reply_or_edit() {
    for edit_again in [false, true] {
        let w = Workspace::new();
        let thread = start(&w);
        w.apply("follow", "commander", json!({"operation":"comment","thread":thread,"body":"A separate request."}));
        w.apply("edit", "commander", json!({"operation":"amend","thread":thread,"comment":"intent","body":"Corrected first request."}));
        let before = w.show();
        let a = owed(&before, "intent").unwrap();
        let b = owed(&before, "follow").unwrap();
        for item in [&a, &b] {
            w.apply(&format!("read-{}", item["comment"].as_str().unwrap()), "worker-a", json!({"operation":"acknowledge","thread":thread,"comment":item["comment"],"digest":item["digest"]}));
        }
        w.apply("note", "worker-a", json!({"operation":"comment","thread":thread,"body":"A general note."}));
        assert_eq!(w.show()["owed_replies"], before["owed_replies"], "reading both identifies no target");
        if edit_again {
            w.apply("edit-again", "commander", json!({"operation":"amend","thread":thread,"comment":"intent","body":"Corrected again."}));
            let view = w.show();
            assert_eq!(owed(&view, "follow"), Some(b), "a later edit cannot assign the note to the follow-up");
            assert_ne!(owed(&view, "intent").unwrap()["digest"], a["digest"]);
        } else {
            success(reply(&w, "worker-a", "answer-b", &thread, "follow", b["digest"].as_str().unwrap(), "Only the follow-up."));
            assert_eq!(w.show()["owed_replies"], json!([a]), "a later explicit reply cannot assign the earlier note");
            w.apply("legacy-b", "worker-a", json!({"operation":"comment","thread":thread,"body":"More on the follow-up.","in_reply_to":"follow"}));
            assert_eq!(w.show()["owed_replies"], json!([a]), "a digestless link to the other message cannot close this one");
            w.apply("promise-b", "worker-a", json!({"operation":"promise","thread":thread,"source":"follow","body":"Verify the follow-up.","deadline":"2099-01-01T00:00:00Z"}));
            assert_eq!(w.show()["owed_replies"], json!([a]), "a promise on the follow-up cannot answer the correction");
            w.apply("withdraw-b", "worker-a", json!({"operation":"resolve_promise","thread":thread,"promise":"promise-b","evidence":null,"reason":"No longer needed."}));
            assert_eq!(w.show()["owed_replies"], json!([a]), "the comment a promise resolution writes answers nothing");
            w.apply("sole", "worker-a", json!({"operation":"comment","thread":thread,"body":"Now only the correction remains."}));
            assert_eq!(w.show()["owed_replies"], json!([a]), "an untargeted note cannot attach to corrected text even when sole");
            success(reply(&w, "worker-a", "answer-a", &thread, "intent", a["digest"].as_str().unwrap(), "Only the correction."));
            assert_eq!(w.show()["owed_replies"], json!([]));
        }
    }
}

#[test]
fn a_later_correction_does_not_reopen_a_follow_up_already_answered_on_its_own() {
    let w = Workspace::new();
    let thread = start(&w);
    w.apply("follow", "commander", json!({"operation":"comment","thread":thread,"body":"A separate request."}));
    let b = owed(&w.show(), "follow").unwrap();
    success(reply(&w, "worker-a", "answer-b", &thread, "follow", b["digest"].as_str().unwrap(), "Answering the follow-up."));
    assert_eq!(w.show()["owed_replies"], json!([]));
    w.apply("edit", "commander", json!({"operation":"amend","thread":thread,"comment":"intent","body":"Corrected after the reply."}));
    let view = w.show();
    assert_eq!(view["owed_replies"].as_array().unwrap().len(), 1);
    assert_eq!(view["owed_replies"][0]["comment"], "intent");
    let digest = &view["owed_replies"][0]["digest"];
    w.apply("read-a", "worker-a", json!({"operation":"acknowledge","thread":thread,"comment":"intent","digest":digest}));
    w.apply("bind-b", "worker-b", binding(1, "worker-b"));
    w.apply("after-handoff", "worker-b", json!({"operation":"comment","thread":thread,"body":"A note before reading."}));
    assert_eq!(owed(&w.show(), "intent").unwrap()["digest"], *digest, "a previous main's read does not belong to the next main");
    assert!(owed(&w.show(), "follow").is_none(), "the previous main's answer stays bound to its read version");
}

#[test]
fn a_legacy_link_can_identify_an_unamended_follow_up_but_not_a_corrected_version() {
    let w = Workspace::new();
    let thread = start(&w);
    w.apply("follow", "commander", json!({"operation":"comment","thread":thread,"body":"A separate request."}));
    w.apply("edit", "commander", json!({"operation":"amend","thread":thread,"comment":"intent","body":"Corrected request."}));
    let a = owed(&w.show(), "intent").unwrap();
    w.apply("legacy-b", "worker-a", json!({"operation":"comment","thread":thread,"in_reply_to":"follow","body":"Answer the single version of the follow-up."}));
    assert_eq!(w.show()["owed_replies"], json!([a]), "the original target has one known text");
    w.apply("read-a", "worker-a", json!({"operation":"acknowledge","thread":thread,"comment":"intent","digest":a["digest"]}));
    w.apply("legacy-a", "worker-a", json!({"operation":"comment","thread":thread,"in_reply_to":"intent","body":"No version named."}));
    w.apply("promise-a", "worker-a", json!({"operation":"promise","thread":thread,"source":"intent","body":"Verify this.","deadline":"2099-01-01T00:00:00Z"}));
    assert_eq!(w.show()["owed_replies"], json!([a]), "a server snapshot cannot supply the version the author read");
}

#[test]
fn a_note_counts_only_for_the_session_responsible_when_it_was_written() {
    let w = Workspace::new();
    let thread = start(&w);
    w.apply("edit", "commander", json!({"operation":"amend","thread":thread,"comment":"intent","body":"Corrected request."}));
    let corrected = owed(&w.show(), "intent").unwrap();
    let digest = corrected["digest"].clone();
    w.apply("read-b", "worker-b", json!({"operation":"acknowledge","thread":thread,"comment":"intent","digest":digest}));
    w.apply("note-b", "worker-b", json!({"operation":"comment","thread":thread,"body":"A note before owning the conversation."}));
    assert_eq!(owed(&w.show(), "intent").unwrap()["session"], "worker-a");
    let generation = || w.show()["threads"][0]["generation"].clone();
    let assign = |session: &str| json!({"operation":"assign","thread":thread,"generation":generation(),"session":session,"reason":"Own the request."});
    w.apply("delegate", "worker-a", assign("worker-b"));
    let moved = owed(&w.show(), "intent").expect("a note written before ownership answers nothing");
    assert_eq!((&moved["session"], &moved["digest"]), (&json!("worker-b"), &digest));
    w.apply("return", "worker-a", json!({"operation":"return_thread","thread":thread,"generation":generation(),"session":"worker-b"}));
    assert_eq!(owed(&w.show(), "intent").unwrap()["session"], "worker-a");
    success(reply(&w, "worker-a", "exact", &thread, "intent", digest.as_str().unwrap(), "Answered while responsible."));
    assert!(owed(&w.show(), "intent").is_none());
    w.apply("delegate-again", "worker-a", assign("worker-b"));
    assert!(owed(&w.show(), "intent").is_none(), "an answer by the responsible session survives a later assignment");
}

#[test]
fn an_exact_resolution_and_answer_survive_reassignment() {
    let w = Workspace::new();
    let thread = start(&w);
    w.apply("follow", "commander", json!({"operation":"comment","thread":thread,"body":"A separate request."}));
    w.apply("edit", "commander", json!({"operation":"amend","thread":thread,"comment":"intent","body":"Corrected first request."}));
    let before = w.show();
    let a = owed(&before, "intent").unwrap();
    let b = owed(&before, "follow").unwrap();
    w.apply("resolve-b", "worker-a", json!({"operation":"resolve_reply","thread":thread,"source":"follow","digest":b["digest"],"reason":"Settled in person."}));
    success(reply(&w, "worker-a", "answer-a", &thread, "intent", a["digest"].as_str().unwrap(), "Answering the correction."));
    assert_eq!(w.show()["owed_replies"], json!([]));
    let generation = || w.show()["threads"][0]["generation"].clone();
    w.apply("delegate", "worker-a", json!({"operation":"assign","thread":thread,"generation":generation(),"session":"worker-b","reason":"Own the request."}));
    assert_eq!(w.show()["owed_replies"], json!([]), "a later owner does not undo what the responsible session settled");
    w.apply("return", "worker-a", json!({"operation":"return_thread","thread":thread,"generation":generation(),"session":"worker-b"}));
    assert_eq!(w.show()["owed_replies"], json!([]));
}

#[test]
fn a_note_saved_before_receivers_were_recorded_keeps_answering_the_sole_unamended_request() {
    let w = Workspace::new();
    let thread = start(&w);
    w.apply("first-answer", "worker-a", json!({"operation":"comment","thread":thread,"body":"Answering the first request."}));
    w.apply("follow", "commander", json!({"operation":"comment","thread":thread,"body":"A separate request."}));
    w.apply("second-answer", "worker-a", json!({"operation":"comment","thread":thread,"body":"Answering the follow-up."}));
    assert!(owed(&w.show(), "follow").is_some(), "a new note after a follow-up does not identify its version");
    let legacy = |ids: &[&str]| {
        let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
        for id in ids {
            db.execute("UPDATE workspace_comments SET source=json_remove(source,'$.record.receiver') WHERE id=?1", [id]).unwrap();
        }
    };
    legacy(&["first-answer", "second-answer"]);
    assert_eq!(w.show()["owed_replies"], json!([]), "upgrading does not reopen what the old rule settled");
    w.apply("edit", "commander", json!({"operation":"amend","thread":thread,"comment":"follow","body":"Corrected follow-up."}));
    w.apply("third-answer", "worker-a", json!({"operation":"comment","thread":thread,"body":"Old-style note."}));
    legacy(&["third-answer"]);
    assert!(owed(&w.show(), "follow").is_some(), "a legacy note never settles a corrected text");
}

#[test]
fn a_legacy_note_counts_only_for_who_owned_the_conversation_when_it_was_written() {
    let w = Workspace::new();
    let thread = start(&w);
    w.apply("follow", "commander", json!({"operation":"comment","thread":thread,"body":"A separate request."}));
    w.apply("foreign-note", "worker-b", json!({"operation":"comment","thread":thread,"body":"A progress note before ownership."}));
    let drop_receiver = |id: &str| {
        let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
        db.execute("UPDATE workspace_comments SET source=json_remove(source,'$.record.receiver') WHERE id=?1", [id]).unwrap();
    };
    drop_receiver("foreign-note");
    assert!(owed(&w.show(), "follow").is_some(), "a pre-upgrade note by the future owner answers nothing yet");
    let generation = || w.show()["threads"][0]["generation"].clone();
    w.apply("delegate", "worker-a", json!({"operation":"assign","thread":thread,"generation":generation(),"session":"worker-b","reason":"Own the request."}));
    assert!(owed(&w.show(), "follow").is_some(), "assignment does not turn an earlier legacy note into an answer");
    w.apply("return", "worker-a", json!({"operation":"return_thread","thread":thread,"generation":generation(),"session":"worker-b"}));
    assert!(owed(&w.show(), "follow").is_some(), "returning to main does not restore an invalid legacy settlement");

    let w2 = Workspace::new();
    let t2 = start(&w2);
    w2.apply("follow-2", "commander", json!({"operation":"comment","thread":t2,"body":"A follow-up answered by the owner."}));
    w2.apply("owner-answer", "worker-a", json!({"operation":"comment","thread":t2,"body":"The owner's pre-upgrade answer."}));
    let db = rusqlite::Connection::open(w2.store.join("journal.sqlite3")).unwrap();
    db.execute("UPDATE workspace_comments SET source=json_remove(source,'$.record.receiver') WHERE id='owner-answer'", []).unwrap();
    assert!(owed(&w2.show(), "follow-2").is_none(), "the owner's legacy answer settles while it owns the thread");
    let generation2 = || w2.show()["threads"][0]["generation"].clone();
    w2.apply("delegate-2", "worker-a", json!({"operation":"assign","thread":t2,"generation":generation2(),"session":"worker-b","reason":"Own the request."}));
    assert!(owed(&w2.show(), "follow-2").is_none(), "a later assignment does not undo the owner's legacy answer");
    w2.apply("return-2", "worker-a", json!({"operation":"return_thread","thread":t2,"generation":generation2(),"session":"worker-b"}));
    assert!(owed(&w2.show(), "follow-2").is_none());
}

#[test]
fn a_session_addressed_conversation_keeps_its_receiver_for_legacy_notes() {
    let w = Workspace::new();
    let _ = start(&w);
    let created = w.apply("session-intent", "commander", json!({"operation":"discuss","target":{"kind":"session","id":"worker-b"},"body":"A request addressed to worker-b.","session":null}));
    let thread = created["result"]["thread"].as_str().unwrap().to_owned();
    assert_eq!(owed(&w.show(), "session-intent").unwrap()["session"], "worker-b");
    let drop_receiver = |id: &str| {
        let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
        db.execute("UPDATE workspace_comments SET source=json_remove(source,'$.record.receiver') WHERE id=?1", [id]).unwrap();
    };
    w.apply("main-note", "worker-a", json!({"operation":"comment","thread":thread,"body":"Main is not the receiver of this session target."}));
    drop_receiver("main-note");
    assert_eq!(owed(&w.show(), "session-intent").unwrap()["session"], "worker-b", "a legacy note from main cannot answer a session-addressed thread");
    w.apply("owner-note", "worker-b", json!({"operation":"comment","thread":thread,"body":"The session target's pre-upgrade answer."}));
    drop_receiver("owner-note");
    assert!(owed(&w.show(), "session-intent").is_none(), "the session target's legacy note settles its own request");
}

#[test]
fn a_take_by_the_bound_main_keeps_the_main_route_for_legacy_notes() {
    let w = Workspace::new();
    let _ = start(&w);
    w.apply("task-open", "commander", json!({"operation":"open","title":"Main route task","body":"Task body","requirements":"A condition.","session":null,"consumer":"commander"}));
    let task = "ws-task-open-task";
    w.apply("take-main", "worker-a", json!({"operation":"take","task":task,"expected":w.basis_for(task)}));
    let state = w.show()["threads"].as_array().unwrap().iter().find(|t| t["id"] == task).unwrap().clone();
    assert_eq!(state["session"], "worker-a");
    assert_eq!(state["route_role"], "main");
    w.apply("bind-b", "worker-b", binding(1, "worker-b"));
    w.apply("follow-task", "commander", json!({"operation":"comment","thread":task,"body":"A request on the main-routed task."}));
    let drop_receiver = |id: &str| {
        let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
        db.execute("UPDATE workspace_comments SET source=json_remove(source,'$.record.receiver') WHERE id=?1", [id]).unwrap();
    };
    w.apply("former-main-note", "worker-a", json!({"operation":"comment","thread":task,"body":"The former main's note."}));
    drop_receiver("former-main-note");
    assert_eq!(owed(&w.show(), "follow-task").unwrap()["session"], "worker-b", "a take by the bound main leaves the route following main");
    w.apply("current-main-note", "worker-b", json!({"operation":"comment","thread":task,"body":"The current main's legacy answer."}));
    drop_receiver("current-main-note");
    assert!(owed(&w.show(), "follow-task").is_none());
}

#[test]
fn an_explicit_outcome_link_closes_the_unamended_request_it_names() {
    let w = Workspace::new();
    let thread = start(&w);
    w.apply("follow", "commander", json!({"operation":"comment","thread":thread,"body":"A separate request."}));
    w.apply("note", "worker-a", json!({"operation":"comment","thread":thread,"body":"Not doing this one."}));
    assert!(owed(&w.show(), "follow").is_some());
    w.apply("link", "worker-a", json!({"operation":"message_outcome","thread":thread,"source":"follow","kind":"declined","reference":"note","reason":"Out of scope."}));
    let view = w.show();
    assert_eq!(view["owed_replies"], json!([]));
    assert_eq!(outcomes(&view, "follow")[0]["kind"], "declined");
    w.apply("edit", "commander", json!({"operation":"amend","thread":thread,"comment":"follow","body":"Corrected follow-up."}));
    assert!(owed(&w.show(), "follow").is_some(), "a correction reopens what the link closed");
}

#[test]
fn a_peer_request_decline_records_its_reason_and_settles_only_the_exact_digest() {
    let w = Workspace::new();
    let thread = start(&w);
    success(send(&w, "worker-b", "peer-req", &["reply", "--request", &thread, "Check the rollout."]));
    let view = w.show();
    let request = owed(&view, "peer-req").expect("peer request is owed to main");
    let digest = request["digest"].as_str().unwrap().to_owned();
    let decline = |key: &str, digest: &str, reason: &str, body: &str| {
        send(&w, "worker-a", key, &["reply", "--decline", &thread, "peer-req", digest, reason, body])
    };
    let receipt = success(decline("peer-decline", &digest, "Not applicable.", "Cannot do this."));
    let view = w.show();
    assert!(owed(&view, "peer-req").is_none());
    let linked = outcomes(&view, "peer-req");
    assert_eq!(linked.len(), 1);
    assert_eq!(linked[0]["kind"], "declined");
    assert_eq!(linked[0]["reason"], "Not applicable.");
    assert_eq!(linked[0]["reference"], "peer-decline");
    assert_eq!(linked[0]["digest"], digest);
    assert_eq!(success(decline("peer-decline", &digest, "Not applicable.", "Cannot do this.")), receipt);
    w.apply("peer-edit", "worker-b", json!({"operation":"amend","thread":thread,"comment":"peer-req","body":"Check the rollout in production."}));
    let view = w.show();
    let edited = owed(&view, "peer-req").expect("an amendment reopens the peer request");
    let edited_digest = edited["digest"].as_str().unwrap().to_owned();
    assert_ne!(edited_digest, digest);
    let stale = decline("peer-decline-stale", &digest, "Old text.", "Answered the older text only.");
    assert_eq!(stale.status.code(), Some(2));
    assert!(w.show()["comments"].as_array().unwrap().iter().all(|c| c["id"] != "peer-decline-stale"));
    assert_eq!(owed(&w.show(), "peer-req").unwrap()["digest"], edited_digest);
    assert_eq!(outcomes(&w.show(), "peer-req").len(), 1, "a stale decline does not link a new outcome");
    let blank = decline("peer-decline-blank", &edited_digest, "   ", "No reason.");
    assert_eq!(blank.status.code(), Some(2));
    assert!(w.show()["comments"].as_array().unwrap().iter().all(|c| c["id"] != "peer-decline-blank"));
    assert!(owed(&w.show(), "peer-req").is_some());
    success(decline("peer-decline-current", &edited_digest, "Out of scope.", "Declined the correction."));
    assert!(owed(&w.show(), "peer-req").is_none());
    assert_eq!(outcomes(&w.show(), "peer-req").len(), 2);
    w.apply("peer-edit-2", "worker-b", json!({"operation":"amend","thread":thread,"comment":"peer-req","body":"Check production with the fallback."}));
    assert!(owed(&w.show(), "peer-req").is_some(), "a later amendment reopens a declined peer request");
}

#[test]
fn digestless_or_unowned_peer_outcomes_and_reason_only_notes_are_refused() {
    let w = Workspace::new();
    let thread = start(&w);
    success(send(&w, "worker-b", "peer-req", &["reply", "--request", &thread, "Check the rollout."]));
    let digest = owed(&w.show(), "peer-req").unwrap()["digest"].as_str().unwrap().to_owned();
    w.reject("peer-digestless-decline", "worker-a", json!({"operation":"comment","thread":thread,"body":"Declined without a digest.","in_reply_to":"peer-req","outcome":"declined","reason":"No digest."}));
    assert!(owed(&w.show(), "peer-req").is_some());
    assert!(outcomes(&w.show(), "peer-req").is_empty());
    w.reject("reason-only", "worker-a", json!({"operation":"comment","thread":thread,"body":"A plain note.","in_reply_to":"peer-req","reason":"No outcome."}));
    assert!(w.show()["comments"].as_array().unwrap().iter().all(|c| c["id"] != "reason-only"));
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
    success(send(&w, "worker-b", "peer-req", &["reply", "--request", &thread, "Check the rollout."]));
    let view = w.show();
    let peer = owed(&view, "peer-req").unwrap();
    let digest = peer["digest"].as_str().unwrap().to_owned();
    let generation = view["threads"].as_array().unwrap().iter().find(|t| t["id"] == thread).unwrap()["generation"].clone();
    w.apply("delegate", "worker-a", json!({"operation":"assign","thread":thread,"generation":generation,"session":"worker-b","reason":"Own the request."}));
    let view = w.show();
    assert_eq!(owed(&view, "peer-req").unwrap()["session"], "worker-a", "a peer request stays with the bound main after reassignment");
    success(send(&w, "worker-a", "peer-decline", &["reply", "--decline", &thread, "peer-req", &digest, "Not applicable.", "Cannot do this."]));
    let view = w.show();
    assert!(owed(&view, "peer-req").is_none());
    let linked = outcomes(&view, "peer-req");
    assert_eq!(linked.len(), 1);
    assert!(linked[0]["unassigned"].is_null(), "main's peer decline is assigned even when the conversation moved: {}", linked[0]);
}
