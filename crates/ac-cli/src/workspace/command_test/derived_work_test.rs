use super::*;
use std::process::Command;

/// The conversation as a participant on another machine reads it: its own credential, not the
/// conversation's owner, through `show` and the MCP bridge.
fn read_as(w: &Workspace, session: &str, thread: &str) -> Value {
    let view = super::super::success(
        Command::new(env!("CARGO_BIN_EXE_ac"))
            .args(["workspace", "show"])
            .arg(&w.endpoint)
            .arg(w.credential(session))
            .output()
            .unwrap(),
    );
    view["threads"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == thread)
        .unwrap()
        .clone()
}

fn derived(row: &Value) -> Vec<Value> {
    row.get("derived")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
}

fn one<'a>(rows: &'a [Value], title: &str) -> &'a Value {
    let found: Vec<_> = rows.iter().filter(|r| r["title"] == title).collect();
    assert_eq!(found.len(), 1, "{rows:?}");
    found[0]
}

fn made(w: &Workspace, key: &str, (thread, mission): (&str, &str), title: &str) -> String {
    // The edition is routed to the session on the other machine, as a pickup would route it.
    let session = (key == "edition").then_some("worker-b");
    let request = json!({"operation":"work","thread":thread,"basis":super::thread(w,thread)["basis"],"mission":mission,"mission_revision":1,"title":title,"requirements":"Retain the failure control and verify the consumer path.","consumer":"worker-a","session":session});
    w.apply(key, "worker-a", request)["result"]["object"]
        .as_str()
        .unwrap()
        .to_owned()
}

fn messages(w: &Workspace, thread: &str) -> usize {
    w.show()["comments"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| c["thread"] == thread)
        .count()
}

#[test]
fn a_participant_reads_who_took_work_made_from_the_conversation_and_what_came_back() {
    let mut w = Workspace::new();
    let main = start(&w);
    w.apply("register-c","commander",json!({"operation":"register","session":"worker-c","engine":"codex","provider_session":"fixture-c","label":"worker-c"}));
    let key = Command::new(env!("CARGO_BIN_EXE_ac"))
        .args(["workspace", "key"])
        .arg(&w.store)
        .arg("worker-c")
        .output()
        .unwrap();
    assert!(key.status.success());
    // The participant proposes in words only; nothing records that as work.
    w.apply("proposal","worker-c",json!({"operation":"comment","thread":main,"body":"I could build the parser on my machine."}));
    let mission = create_mission(&w, &main);
    // How far the conversation had been read when the edition was made: the entry's link back.
    let read = super::thread(&w, &main)["coverage"].clone();
    let edition = made(
        &w,
        "edition",
        (&main, &mission),
        "Edition scenes keep their images",
    );
    made(
        &w,
        "reader",
        (&main, &mission),
        "Reader links open the same slide",
    );
    // A sibling of the same goal made from another conversation is not this conversation's work.
    let other = w.apply("other","commander",json!({"operation":"discuss","target":{"kind":"mission","id":mission},"session":null,"body":"A separate investigation."}))["result"]["thread"].as_str().unwrap().to_owned();
    assert!(flagged(&w, &other));
    let sibling = made(&w, "sibling", (&other, &mission), "Separate investigation");
    assert!(!flagged(&w, &other));
    let before = derived(&read_as(&w, "worker-c", &main));
    assert_eq!(before.len(), 2, "{before:?}");
    assert!(before.iter().all(|r| r["task"] != sibling));
    let made_by = w.show()["interpretations"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["kind"] == "work" && i["object"] == edition)
        .unwrap()["id"]
        .clone();
    let link = |rows: &[Value]| {
        let row = one(rows, "Edition scenes keep their images");
        assert_eq!(row["interpretation"]["id"], made_by);
        assert_eq!(row["interpretation"]["read_up_to"], read);
    };
    link(&before);
    for row in &before {
        assert!(row["take"].is_null() && row["result"].is_null(), "{row}");
        assert_eq!(row["phase"], "ready");
        assert_eq!(row["interpretation"]["by"], "worker-a");
    }
    assert_eq!(
        derived(&read_as(&w, "worker-c", &other))[0]["task"],
        sibling
    );
    let spoken = messages(&w, &main);
    // Delivery of the original conversation; the report notice to main on the task's own
    // conversation is the existing route and is not this conversation's input.
    let here = |w: &Workspace| -> Vec<Value> {
        w.show()["delivery"]["pending"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|p| p["thread"] == main)
            .cloned()
            .collect()
    };
    let pending = here(&w);

    // Another session takes one of them; the other stays untaken.
    let source = w.show()["comments"][0]["source"].clone();
    w.apply("grant-b","commander",json!({"operation":"grant","session":"worker-b","scope":{"kind":"company"},"capabilities":["work"],"source":source,"reason":"Fixture execution authority"}));
    w.apply(
        "take",
        "worker-b",
        json!({"operation":"take","task":edition,"expected":w.basis_for(&edition)}),
    );
    let rows = derived(&read_as(&w, "worker-c", &main));
    let taken = one(&rows, "Edition scenes keep their images");
    assert_eq!(taken["take"]["by"], "worker-b");
    assert_eq!(taken["take"]["current"], true);
    assert_eq!(taken["phase"], "running");
    assert!(one(&rows, "Reader links open the same slide")["take"].is_null());

    w.apply("report","worker-b",json!({"operation":"report","task":edition,"expected":w.basis_for(&edition),"sortie":"ws-take","summary":"Images are sealed at capture.","evidence":[{"reference":"fixture","observation":"Reproduced and fixed."}]}));
    let rows = derived(&read_as(&w, "worker-c", &main));
    let back = one(&rows, "Edition scenes keep their images");
    assert_eq!(back["result"]["report"], "ws-report");
    assert_eq!(back["result"]["by"], "worker-b");
    assert_eq!(back["result"]["outcome"], "delivered");
    assert_eq!(back["result"]["current"], true);
    assert_eq!(back["phase"], "reported");
    // The other task waits on a condition: a hold comes back as a hold.
    let reader = one(&rows, "Reader links open the same slide")["task"]
        .as_str()
        .unwrap()
        .to_owned();
    w.apply(
        "take-reader",
        "worker-a",
        json!({"operation":"take","task":reader,"expected":w.basis_for(&reader)}),
    );
    w.apply("hold","worker-a",json!({"operation":"wait","task":reader,"expected":w.basis_for(&reader),"sortie":"ws-take-reader","reason":"The pinned version is not prepared.","resume_when":"The version is prepared on both machines.","uncertain":false}));
    let rows = derived(&read_as(&w, "worker-c", &main));
    let held = one(&rows, "Reader links open the same slide");
    assert_eq!(held["take"]["by"], "worker-a");
    assert_eq!(held["result"]["outcome"], "waiting");
    assert_eq!(
        held["result"]["resume_when"],
        "The version is prepared on both machines."
    );
    assert_eq!(held["phase"], "waiting");
    // Takes, reports and holds reached the reader without one more message in its conversation.
    assert_eq!(messages(&w, &main), spoken);
    assert_eq!(here(&w), pending);
    let inbox = super::inbox(&w, "worker-a");
    let routed = inbox["threads"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == main)
        .unwrap();
    assert_eq!(derived(routed), rows);
    let listed: Vec<_> = inbox["journal"]["tasks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["id"].clone())
        .collect();
    assert!(listed.contains(&json!(edition)), "{listed:?}");
    assert!(listed.contains(&json!(reader)), "{listed:?}");
    // Moving the held task to another session reopens it: the take stays the session that took it,
    // not the conversation's new receiver.
    let route = super::thread(&w, &reader);
    w.apply("move","worker-a",json!({"operation":"assign","thread":reader,"generation":route["generation"],"expected":route["basis"]["task"]["expected"],"session":"worker-b","reason":"The other machine has the version."}));
    let moved = derived(&read_as(&w, "worker-c", &main));
    let moved = one(&moved, "Reader links open the same slide");
    assert_eq!(super::thread(&w, &reader)["session"], "worker-b");
    assert_eq!(moved["take"]["by"], "worker-a");
    assert_eq!(moved["take"]["current"], false);

    // Rework clears the task's owner, yet who took it and what came back stay readable.
    w.apply("reject","worker-a",json!({"operation":"assess","task":edition,"expected":w.basis_for(&edition),"report":"ws-report","verdict":"reject","summary":"Needs the restore path.","evidence":[{"reference":"fixture","observation":"Restore path unchecked."}]}));
    w.apply("correct","worker-c",json!({"operation":"amend","thread":main,"comment":"proposal","body":"I could build the parser in Rust on my machine."}));
    // A changed goal reopens every task under it; the reader still sees what was returned.
    w.apply("revise-goal","worker-a",json!({"operation":"interpret","thread":main,"basis":super::thread(&w,&main)["basis"],"mission":mission,"mission_revision":1,"title":"First use works","intent":"A changed intent after the reports.","source":w.show()["comments"][0]["source"],"reason":"The goal changed."}));
    w.stop();
    w.start();
    let rows = derived(&read_as(&w, "worker-c", &main));
    let reworked = one(&rows, "Edition scenes keep their images");
    assert_eq!(reworked["phase"], "ready");
    assert_eq!(reworked["take"]["by"], "worker-b");
    assert_eq!(reworked["take"]["current"], false);
    assert_eq!(reworked["result"]["current"], false);
    assert_eq!(reworked["result"]["verdict"]["verdict"], "reject");
    // The participant's correction and the restart leave the link to the conversation as it was.
    link(&rows);
    let reopened = one(&rows, "Reader links open the same slide");
    assert_eq!(reopened["phase"], "ready");
    assert_eq!(reopened["take"]["current"], false);
    assert_eq!(reopened["result"]["outcome"], "waiting");
    assert_eq!(reopened["result"]["current"], false);
    assert_eq!(rows.len(), 2);

    // Taken again and accepted: both stay current, and the result names the take it came from.
    w.apply(
        "retake",
        "worker-b",
        json!({"operation":"take","task":edition,"expected":w.basis_for(&edition)}),
    );
    w.apply("report-again","worker-b",json!({"operation":"report","task":edition,"expected":w.basis_for(&edition),"sortie":"ws-retake","summary":"Restore path sealed too.","evidence":[{"reference":"fixture","observation":"Restore checked."}]}));
    w.apply("accept","worker-a",json!({"operation":"assess","task":edition,"expected":w.basis_for(&edition),"report":"ws-report-again","verdict":"accept","summary":"Both paths sealed.","evidence":[{"reference":"fixture","observation":"Counterexample: Today's image in a past scene.\nRuled out by replaying the past scene."}]}));
    let rows = derived(&read_as(&w, "worker-c", &main));
    let done = one(&rows, "Edition scenes keep their images");
    assert_eq!(done["phase"], "accepted");
    assert_eq!(done["take"]["sortie"], "ws-retake");
    assert_eq!(done["take"]["current"], true);
    assert_eq!(done["result"]["sortie"], "ws-retake");
    assert_eq!(done["result"]["current"], true);
    assert_eq!(done["result"]["verdict"]["verdict"], "accept");

    // The bridge a participant connects to the conversation reads the same rows.
    let results = super::mcp::run(
        &w,
        &main,
        "worker-c",
        &[
            json!({"name":"evidence","arguments":{}}),
            json!({"name":"status","arguments":{}}),
        ],
    );
    let status = super::mcp::data(&results[1]);
    assert_eq!(derived(&status["thread"]), rows);
    // Nothing in all of this wrote to, or waits for delivery in, the original conversation beyond
    // the participant's own correction of its message.
    assert_eq!(messages(&w, &main), spoken);
    assert_eq!(here(&w), pending);
}

fn flagged(w: &Workspace, thread: &str) -> bool {
    let home = &w.show()["home"];
    let requests = home["requests"].as_array();
    requests.is_some_and(|rows| rows.contains(&json!(thread)))
}

#[test]
fn only_main_settles_a_request_and_only_with_a_task_or_a_reason() {
    let w = Workspace::new();
    let main = start(&w);
    let mission = create_mission(&w, &main);
    let thread = w.apply("request","commander",json!({"operation":"discuss","target":{"kind":"mission","id":mission},"session":null,"body":"Which release runs?"}))["result"]["thread"].as_str().unwrap().to_owned();
    let say = |key: &str, actor: &str, rest: Value| {
        let mut command = json!({"operation":"comment","thread":thread,"body":"The newest one."});
        let fields = rest.as_object().unwrap().clone();
        command.as_object_mut().unwrap().extend(fields);
        w.apply(key, actor, command);
    };
    let record = |key: &str, actor: &str, reason: Option<&str>| {
        w.apply(key, actor, json!({"operation":"message_outcome","thread":thread,"source":"request","kind":"answered","reference":"answer","reason":reason}));
    };
    say("aside", "worker-b", json!({"body":"I can look it up."}));
    assert!(flagged(&w, &thread), "only another session spoke");
    say("answer", "worker-a", json!({}));
    assert!(flagged(&w, &thread), "a reply alone");
    say("linked", "worker-a", json!({"in_reply_to":"request"}));
    say(
        "guess",
        "worker-b",
        json!({"in_reply_to":"request","reason":"I looked it up."}),
    );
    for (key, blank) in [("tab", "\t"), ("line", "\n"), ("wide", "\u{3000}")] {
        say(
            key,
            "worker-a",
            json!({"in_reply_to":"request","reason":blank}),
        );
    }
    record("noted", "worker-a", None);
    record("claimed", "worker-b", Some("I looked it up."));
    assert!(flagged(&w, &thread), "no reason from main");
    record("handled", "worker-a", Some("Named the running release."));
    assert!(!flagged(&w, &thread), "main gave a reason");
    say(
        "again",
        "commander",
        json!({"body":"Install it elsewhere."}),
    );
    assert!(flagged(&w, &thread), "newer message");
    say(
        "no",
        "worker-a",
        json!({"in_reply_to":"again","outcome":"declined","reason":"That machine is retired."}),
    );
    assert!(!flagged(&w, &thread), "main declined");
    let answer = |key: &str, body: &str, images: Value| {
        let ask = format!("ask-{key}");
        let asked = w.apply(&ask, "worker-a", question(&w, &thread, "commander"));
        w.apply(key, "commander", json!({"operation":"answer","thread":thread,"question":ask,"basis":asked["result"]["response_basis"],"body":body,"images":images}));
    };
    answer("choice", "Installation", json!([]));
    assert!(!flagged(&w, &thread), "only a choice");
    answer("drawn", "Installation", json!([upload_image(&w)["id"]]));
    assert!(flagged(&w, &thread), "a picture beside the choice");
    let seen = json!({"in_reply_to":"drawn","reason":"Read the picture."});
    say("seen", "worker-a", seen);
    assert!(!flagged(&w, &thread), "main handled the picture");
    answer(
        "more",
        "Installation\n\nAlso install it on the laptop.",
        json!([]),
    );
    assert!(flagged(&w, &thread), "a request beside the choice");
    let settle = |key: &str, actor: &str| {
        say(
            key,
            actor,
            json!({"in_reply_to":"more","reason":"Installed."}),
        );
    };
    settle("early", "worker-b");
    w.apply("handoff", "worker-a", binding(1, "worker-b"));
    assert!(flagged(&w, &thread), "said before it held main");
    settle("late", "worker-a");
    assert!(flagged(&w, &thread), "said after it held main");
    settle("held", "worker-b");
    w.apply("return", "worker-b", binding(2, "worker-a"));
    assert!(!flagged(&w, &thread), "said while it held main");
}

#[test]
fn an_edited_request_with_no_new_comment_returns_to_the_threads_to_check() {
    let w = Workspace::new();
    let main = start(&w);
    let mission = create_mission(&w, &main);
    let other = w.apply("request","commander",json!({"operation":"discuss","target":{"kind":"mission","id":mission},"session":null,"body":"Show why work stalls."}))["result"]["thread"].as_str().unwrap().to_owned();
    assert!(flagged(&w, &other), "unworked request");
    made(&w, "first", (&other, &mission), "Show why work stalls");
    assert!(!flagged(&w, &other), "worked request");
    let before = messages(&w, &other);
    w.apply("edit","commander",json!({"operation":"amend","thread":other,"comment":"request","body":"Show why work stalls and who is idle."}));
    assert_eq!(messages(&w, &other), before);
    assert!(flagged(&w, &other), "edited after the work");
    made(&w, "second", (&other, &mission), "Show who is idle");
    assert!(!flagged(&w, &other), "re-read after the edit");
}
