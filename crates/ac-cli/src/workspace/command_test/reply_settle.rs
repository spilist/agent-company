use super::super::{
    OWN, Workspace, age_reply, begun, bind_main, handed, hook, hook_request, pane, quiet, said,
    say, sql,
};
use crate::{
    conversation::{create_work, start, work},
    delivery::Overlord,
    success,
};
use serde_json::{Value, json};
use std::process::{Command, Output};

fn ac(w: &Workspace, key: &str, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_ac"))
        .arg("workspace")
        .args(args)
        .env("AC_WORKSPACE_ENDPOINT", &w.endpoint)
        .env("AC_SESSION_CREDENTIAL", w.credential("worker-a"))
        .env("AC_REPLY_KEY", key)
        .output()
        .unwrap()
}

fn owed(w: &Workspace, comment: &str) -> Option<Value> {
    let view = w.show();
    let mut rows = view["owed_replies"].as_array().unwrap().iter();
    rows.find(|row| row["comment"] == comment).cloned()
}

fn forget_receiver(w: &Workspace, id: &str) {
    sql(
        w,
        &format!(
            "UPDATE workspace_comments SET source=json_remove(source,'$.record.receiver') WHERE id='{id}'"
        ),
    );
}

fn overdue_main() -> (Workspace, Overlord, String) {
    let begun = begun(
        "claude",
        vec![pane("%1", "claude", OWN, "working", json!({}))],
    );
    bind_main(&begun.0);
    let _ = handed(&begun.0);
    age_reply(&begun.0, "request");
    begun
}

fn read_tool(w: &Workspace) -> String {
    said(hook(
        w,
        "PreToolUse",
        json!({"tool_name":"Read","tool_input":{}}),
    ))
}

#[test]
fn asking_the_commander_or_an_ordinary_reply_clears_the_debt_and_frees_mains_tools() {
    for args in [
        ["ask", "Which boundary should this cover?"],
        ["reply", "Done and checked."],
    ] {
        let (w, _stand, thread) = overdue_main();
        assert!(
            read_tool(&w).contains("deny"),
            "an overdue message holds tools"
        );
        success(ac(&w, "response", &[args[0], &thread, args[1]]));
        assert_eq!(
            owed(&w, "request"),
            None,
            "{} answers the sole message",
            args[0]
        );
        quiet(
            &w,
            "PreToolUse",
            json!({"tool_name":"Read","tool_input":{}}),
            args[0],
        );
        quiet(&w, "Stop", json!({}), args[0]);
    }
}

#[test]
fn the_ask_a_hook_offers_settles_that_corrected_or_later_message() {
    for corrected in [true, false] {
        let (w, _stand, thread) = overdue_main();
        let due = if corrected {
            w.apply("edit", "commander", json!({"operation":"amend","thread":thread,"comment":"request","body":"Corrected request."}));
            sql(
                &w,
                "UPDATE workspace_amendments SET recorded_at='2026-01-01T00:00:00Z'",
            );
            "request"
        } else {
            success(ac(&w, "first", &["reply", &thread, "Answered the first."]));
            say(&w, "commander", &thread, "second");
            age_reply(&w, "second");
            "second"
        };
        let denied: Value = serde_json::from_str(&read_tool(&w)).unwrap();
        let reason = denied["hookSpecificOutput"]["permissionDecisionReason"]
            .as_str()
            .unwrap();
        let (_, offered) = reason
            .split_once("to ask a decision use ac workspace ")
            .unwrap();
        let (offered, _) = offered.split_once(" (ask needs manage)").unwrap();
        let args: Vec<_> = offered
            .split(' ')
            .map(|word| if word == "TEXT" { "Which one?" } else { word })
            .collect();
        success(ac(&w, "asked", &args));
        assert_eq!(owed(&w, due), None, "corrected: {corrected}");
        let first = success(ac(&w, "asked", &args));
        assert_eq!(first, success(ac(&w, "asked", &args)));
        assert!(!read_tool(&w).contains("deny"), "corrected: {corrected}");
    }
}

#[test]
fn a_question_settles_only_the_text_it_names() {
    let w = Workspace::new();
    let thread = start(&w);
    let digest = || {
        owed(&w, "intent").unwrap()["digest"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    let stale = digest();
    w.apply(
        "edit",
        "commander",
        json!({"operation":"amend","thread":thread,"comment":"intent","body":"Corrected."}),
    );
    let ask = |key: &str, digest: &str| {
        ac(
            &w,
            key,
            &["ask", &thread, "Which one?", "--to", "intent", digest],
        )
    };
    assert!(!ask("unknown", &"0".repeat(64)).status.success());
    assert_eq!(
        w.show()["questions"],
        json!([]),
        "a refused question asks nothing"
    );
    success(ask("stale", &stale));
    let latest = digest();
    assert_ne!(latest, stale, "the corrected text stays owed");
    success(ask("same-question", &latest));
    assert_eq!(w.show()["questions"].as_array().unwrap().len(), 1);
    assert_eq!(
        owed(&w, "intent"),
        None,
        "repeating the question for the text now read settles it"
    );
}

#[test]
fn a_landing_decision_never_answers_the_commanders_only_message() {
    let (w, _stand, thread) = overdue_main();
    say(&w, "worker-a", &thread, "note");
    sql(
        &w,
        "UPDATE workspace_comments SET source=json_set(source,'$.kind','landing_review') WHERE id='note'",
    );
    assert!(owed(&w, "request").is_some());
    sql(
        &w,
        "UPDATE workspace_comments SET source=json_set(source,'$.kind','message') WHERE id='note'",
    );
    assert_eq!(
        owed(&w, "request"),
        None,
        "the same words as a message do answer it"
    );
}

#[test]
fn a_session_without_the_conversation_can_promise_but_not_answer_for_its_owner() {
    let w = Workspace::new();
    let thread = start(&w);
    w.apply("promise-b", "worker-b", json!({"operation":"promise","thread":thread,"source":"intent","body":"I will check.","deadline":"2099-01-01T00:00:00Z"}));
    assert_eq!(w.show()["promises"][0]["actor"], "worker-b");
    assert!(
        owed(&w, "intent").is_some(),
        "the owner still owes the answer"
    );
    let assign = json!({"operation":"assign","thread":thread,"generation":w.show()["threads"][0]["generation"],"session":"worker-b","reason":"Own the request."});
    let (mission, _) = create_work(&w, &thread);
    w.apply("delegate", "worker-a", assign);
    let mut work = work(&w, &thread, &mission);
    work["in_reply_to"] = json!("intent");
    w.apply("work-a", "worker-a", work);
    assert_eq!(
        owed(&w, "intent").unwrap()["session"],
        "worker-b",
        "work main starts is linked and answers nothing"
    );
    w.reject("link-a", "worker-a", json!({"operation":"message_outcome","thread":thread,"source":"intent","kind":"answered","reference":"promise-b"}));
    assert!(owed(&w, "intent").is_some());
}

#[test]
fn a_question_recorded_before_receivers_keeps_the_follow_up_it_settled_closed() {
    let w = Workspace::new();
    let thread = start(&w);
    w.apply(
        "follow",
        "commander",
        json!({"operation":"comment","thread":thread,"body":"A separate request."}),
    );
    let ask = |key: &str| {
        success(ac(&w, key, &["ask", &thread, "Which boundary?"]));
    };
    ask("asked-now");
    assert!(
        owed(&w, "follow").is_some(),
        "a new question names no version of a later message"
    );
    forget_receiver(&w, "asked-now");
    assert_eq!(
        owed(&w, "follow"),
        None,
        "upgrading reopens nothing a question settled"
    );
}

#[test]
fn an_older_hook_is_told_only_what_its_plain_reply_can_settle() {
    let (w, _stand, thread) = overdue_main();
    let old = || {
        let mut told = hook_request(&w, "hook-replies", "worker-a", OWN);
        told["owed"].take().as_array().unwrap().clone()
    };
    assert_eq!(old().len(), 1, "one plain reply settles the only message");
    w.apply("edit", "commander", json!({"operation":"amend","thread":thread,"comment":"request","body":"Corrected request."}));
    assert_eq!(
        old(),
        Vec::<Value>::new(),
        "a plain reply cannot settle a corrected message"
    );
    say(&w, "commander", &thread, "second");
    age_reply(&w, "second");
    for turn in 0..2 {
        assert_eq!(
            old(),
            Vec::<Value>::new(),
            "a plain reply cannot settle a second message"
        );
        say(&w, "worker-a", &thread, &format!("plain-{turn}"));
    }
    let due = owed(&w, "second").expect("the board keeps what the older hook is not told");
    let denied = read_tool(&w);
    assert!(
        denied.contains("deny") && denied.contains(due["digest"].as_str().unwrap()),
        "the current hook still names the exact reply: {denied}"
    );
}

#[test]
fn a_promise_settles_the_exact_text_it_names_and_never_a_text_it_did_not() {
    let w = Workspace::new();
    let thread = start(&w);
    let d0 = owed(&w, "intent").unwrap()["digest"]
        .as_str()
        .unwrap()
        .to_owned();
    w.apply("edit", "commander", json!({"operation":"amend","thread":thread,"comment":"intent","body":"Corrected on a phone."}));
    let d1 = owed(&w, "intent").unwrap()["digest"]
        .as_str()
        .unwrap()
        .to_owned();
    let until = "2099-01-01T00:00:00Z";
    let unnamed = ac(
        &w,
        "unnamed",
        &[
            "reply",
            "--promise",
            &thread,
            "intent",
            until,
            "I will check.",
        ],
    );
    assert_eq!(unnamed.status.code(), Some(2));
    let refusal = String::from_utf8_lossy(&unnamed.stderr).into_owned();
    assert!(
        refusal.contains("corrected") && refusal.contains("reply_digest"),
        "{refusal}"
    );
    let promise = |key: &str, digest: &str| {
        ac(
            &w,
            key,
            &[
                "reply",
                "--promise",
                &thread,
                "intent",
                digest,
                until,
                "I will check.",
            ],
        )
    };
    assert_eq!(promise("unknown", &"0".repeat(64)).status.code(), Some(2));
    assert_eq!(
        w.show()["promises"],
        json!([]),
        "a refused promise records nothing"
    );
    success(promise("stale", &d0));
    assert_eq!(
        owed(&w, "intent").unwrap()["digest"],
        d1,
        "the text read on another device stays owed"
    );
    success(promise("exact", &d1));
    assert_eq!(owed(&w, "intent"), None);
    let view = w.show();
    let digests: Vec<_> = view["promises"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["source_digest"].clone())
        .collect();
    assert_eq!(digests, [json!(d0), json!(d1)]);
    let linked: Vec<_> = view["message_outcomes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|o| o["digest"].clone())
        .collect();
    assert_eq!(linked, [json!(d0), json!(d1)]);
    w.apply(
        "edit-again",
        "commander",
        json!({"operation":"amend","thread":thread,"comment":"intent","body":"Corrected twice."}),
    );
    assert!(owed(&w, "intent").is_some());
}

#[test]
fn a_promise_recorded_before_receivers_keeps_the_corrected_text_it_settled_closed() {
    let w = Workspace::new();
    let thread = start(&w);
    w.apply("early", "worker-a", json!({"operation":"promise","thread":thread,"source":"intent","body":"I will check.","deadline":"2099-01-01T00:00:00Z"}));
    w.apply(
        "edit",
        "commander",
        json!({"operation":"amend","thread":thread,"comment":"intent","body":"Corrected."}),
    );
    let digest = owed(&w, "intent").unwrap()["digest"]
        .as_str()
        .unwrap()
        .to_owned();
    sql(
        &w,
        &format!("UPDATE workspace_promises SET source_digest='{digest}' WHERE id='early'"),
    );
    sql(
        &w,
        "UPDATE workspace_requests SET sequence=sequence+1000 WHERE key='early'",
    );
    forget_receiver(&w, "early");
    assert_eq!(
        owed(&w, "intent"),
        None,
        "upgrading reopens nothing a promise settled"
    );
}
