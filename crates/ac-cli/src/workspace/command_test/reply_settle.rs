use super::super::{
    OWN, Workspace, age_reply, begun, bind_main, handed, hook, hook_request, pane, quiet, said,
    say, sql,
};
use crate::{conversation::start, delivery::Overlord, success};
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
    // An older controller stored the text current when it recorded the promise.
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

#[path = "../owed_messages.rs"]
mod messages;

#[test]
fn settling_reads_only_what_follows_each_last_commander_message() {
    let w = Workspace::new();
    start(&w);
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    db.execute_batch(include_str!("../delivery/main_history.sql"))
        .unwrap();
    let plan = |sql: &str, bound: &dyn rusqlite::ToSql| -> Vec<String> {
        let mut plan = db.prepare(&format!("EXPLAIN QUERY PLAN {sql}")).unwrap();
        let rows = plan.query_map([bound], |r| r.get(3)).unwrap();
        rows.collect::<rusqlite::Result<_>>().unwrap()
    };
    let events = plan(&messages::EVENTS.replace("{message}", "1"), &"worker-a");
    let routes = plan(messages::ROUTES, &"ws-request-task");
    let wide = |line: &&String| {
        line.contains("workspace_request_operation")
            || [
                "SCAN r",
                "SCAN c",
                "SCAN workspace_requests",
                "SCAN workspace_comments",
            ]
            .iter()
            .any(|scan| line.starts_with(scan))
    };
    let found: Vec<_> = events.iter().chain(&routes).filter(wide).collect();
    assert!(found.is_empty(), "{found:?} in {events:?} {routes:?}");
    assert!(
        events
            .iter()
            .any(|line| line.contains("workspace_task_comments (thread=? AND sequence>?)")),
        "{events:?}"
    );
    assert!(
        routes
            .iter()
            .any(|line| line.contains("workspace_request_routes")),
        "{routes:?}"
    );
}
