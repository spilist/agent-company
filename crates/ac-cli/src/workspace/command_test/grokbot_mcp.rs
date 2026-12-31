use super::grokbot_stand_in::{GROK, digest, seat_loop, trial, unlock};
use super::*;
use std::{
    io::Write,
    process::{Command, Stdio},
};

pub(super) fn mcp_run(w: &Workspace, thread: &str, actor: &str, calls: &[Value]) -> Vec<Value> {
    let mut child = Command::new(env!("CARGO_BIN_EXE_ac"))
        .args(["workspace", "mcp", &w.endpoint])
        .arg(w.credential(actor))
        .arg(thread)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    for request in [
        json!({"jsonrpc":"2.0","method":"initialize","id":"start","params":{"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"fixture","version":"1"}}}),
        json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
        json!({"jsonrpc":"2.0","id":0,"method":"tools/list"}),
    ] {
        writeln!(input, "{request}").unwrap();
    }
    for (i, call) in calls.iter().enumerate() {
        let request = json!({"jsonrpc":"2.0","id":i+1,"method":"tools/call","params":call});
        writeln!(input, "{request}").unwrap();
    }
    drop(input);
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success());
    let responses: Vec<Value> = String::from_utf8(output.stdout)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(responses.len(), calls.len() + 2);
    assert_eq!(responses[0]["result"]["protocolVersion"], "2025-11-25");
    assert!(
        responses[1]["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .any(|tool| tool["name"] == "wake")
    );
    responses
        .into_iter()
        .skip(2)
        .enumerate()
        .map(|(i, r)| {
            assert_eq!(r["id"], i + 1);
            r["result"].clone()
        })
        .collect()
}

pub(super) fn mcp_data(result: &Value) -> Value {
    assert_eq!(result["isError"], false, "{result}");
    serde_json::from_str(result["content"][0]["text"].as_str().unwrap()).unwrap()
}

#[test]
fn mcp_tools_wake_open_work_and_hand_over_return_the_result_over_the_real_bridge() {
    let mut w = Workspace::new();
    let (thread, _source, text) = trial(&mut w, 4, 0);
    let out = mcp_run(
        &w,
        &thread,
        GROK,
        &[
            json!({"name":"status"}),
            json!({"name":"wake","arguments":{"comment":"words","digest":text,"attempt":"1"}}),
            json!({"name":"wake","arguments":{"comment":"words","digest":text,"attempt":"1"}}),
            json!({"name":"open_work","arguments":{
                "mission":"ws-request-mission","mission_revision":"1",
                "title":"Bridge work","requirements":"1. Counterexample: Nothing changes.\n2. The bridge opens work.",
                "consumer":"worker-b","comment":"words","digest":text,"attempt":"1"}}),
            json!({"name":"open_work","arguments":{
                "mission":"ws-request-mission","mission_revision":"1",
                "title":"Bridge work","requirements":"1. Counterexample: Nothing changes.\n2. The bridge opens work.",
                "consumer":"worker-b","comment":"words","digest":text,"attempt":"1"}}),
        ],
    );
    assert_eq!(mcp_data(&out[0])["thread"]["id"], thread);
    let woke = mcp_data(&out[1]);
    assert_eq!(woke["result"]["state"], "claimed");
    assert_eq!(mcp_data(&out[2]), woke);
    let opened = mcp_data(&out[3]);
    assert_eq!(opened["result"]["kind"], "work");
    assert_eq!(mcp_data(&out[4]), opened);
    let current = crate::conversation::thread(&w, &thread);
    let follow_up = json!({"operation":"work","thread":thread,"basis":current["basis"],
        "mission":"ws-request-mission","mission_revision":1,
        "title":"Follow-up","requirements":"1. Counterexample: An independent follow-up is lost.\n2. Observe it separately.",
        "consumer":"worker-b","session":"worker-a","in_reply_to":"words"});
    let mut second_open = follow_up.clone();
    second_open["wake_key"] = woke["key"].clone();
    assert!(second_open["wake_key"].is_string());
    w.reject("same-wake-new-work", GROK, second_open);
    let additional = w.apply("follow-up", "commander", follow_up.clone());
    assert_eq!(w.apply("follow-up", "commander", follow_up), additional);
    assert_ne!(additional["result"]["object"], opened["result"]["object"]);
    let task = opened["result"]["object"].as_str().unwrap().to_owned();
    let expected = w.basis_for(&task);
    let taken = w.apply(
        "take",
        "worker-a",
        json!({"operation":"take","task":task,"expected":expected}),
    );
    let sortie = taken["result"]["key"].as_str().unwrap().to_owned();
    w.apply(
        "report",
        "worker-a",
        json!({"operation":"report","task":task,"expected":w.basis_for(&task),"sortie":sortie,
            "summary":"Bridge work changed the disposable target.","commit":"b".repeat(40),
            "evidence":[{"reference":"fixture","observation":"Observed."}]}),
    );
    let hand = json!({"name":"hand_over","arguments":{"comment":"words","digest":text,"body":"Bridge result is ready.","attempt":"1"}});
    let handed = mcp_run(&w, &thread, GROK, &[hand.clone(), hand]);
    assert!(mcp_data(&handed[0])["result"]["comment"].is_string());
    assert_eq!(mcp_data(&handed[0])["result"]["origin"], "commander");
    assert_eq!(mcp_data(&handed[1]), mcp_data(&handed[0]));
    let view = w.show();
    let current = &view["main_brief"]["officer"];
    assert_eq!(current["latest"]["settled"], true);
    assert_eq!(current["latest"]["reply"]["actor"], GROK);
}

#[test]
fn a_lost_open_work_reply_replays_after_an_intervening_comment_and_restart() {
    let mut w = Workspace::new();
    let (thread, _source, text) = trial(&mut w, 4, 0);
    let wake =
        json!({"name":"wake","arguments":{"comment":"words","digest":text,"attempt":"lost-1"}});
    let out = mcp_run(&w, &thread, GROK, &[wake]);
    assert_eq!(mcp_data(&out[0])["result"]["state"], "claimed");
    let open = json!({"name":"open_work","arguments":{
        "mission":"ws-request-mission","mission_revision":"1",
        "title":"Lost reply work",
        "requirements":"1. Counterexample: A retry opens a second task.\n2. The same task returns.",
        "consumer":"worker-b","comment":"words","digest":text,"attempt":"lost-1"}});
    let first = mcp_run(&w, &thread, GROK, std::slice::from_ref(&open));
    let opened = mcp_data(&first[0]);
    assert_eq!(opened["result"]["kind"], "work");
    let task = opened["result"]["object"].as_str().unwrap().to_owned();
    let count_work = |store: &std::path::Path| {
        let db = rusqlite::Connection::open(store.join("journal.sqlite3")).unwrap();
        db.query_row(
            "SELECT count(*) FROM workspace_interpretations WHERE json_extract(document,'$.kind')='work'",
            [],
            |row| row.get::<_, i64>(0),
        )
        .unwrap()
    };
    let work_before = count_work(&w.store);
    let basis_before = crate::conversation::thread(&w, &thread)["basis"].clone();

    w.apply(
        "intervening-comment",
        "commander",
        json!({"operation":"comment","thread":thread,"body":"An unrelated later note."}),
    );
    let basis_after = crate::conversation::thread(&w, &thread)["basis"].clone();
    assert_ne!(basis_before["coverage"], basis_after["coverage"]);
    w.stop();
    w.start();

    let second = mcp_run(&w, &thread, GROK, &[open]);
    assert_eq!(mcp_data(&second[0]), opened);
    assert_eq!(
        count_work(&w.store),
        work_before,
        "the retry must not open any additional task"
    );
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    let work: i64 = db
        .query_row(
            "SELECT count(*) FROM workspace_interpretations WHERE json_extract(document,'$.kind')='work' AND json_extract(document,'$.object')=?1",
            [&task],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(work, 1, "the retry must not open a second task");
    seat_loop(&w, "lock", json!({"stand_in_lock":"grant-officer"}));
    crate::delivery::install_main(&w, "worker-b", "commission-restored", "bind-restored");
    w.apply(
        "answered-first",
        "worker-b",
        json!({"operation":"comment","thread":thread,"body":"Main delivered the result.",
            "in_reply_to":"words","outcome":"answered"}),
    );
    w.apply("vacate-again", "commander",
        json!({"operation":"revoke_commission","commission":"commission-restored","reason":"Return to stand-in"}));
    unlock(&w, "unlock-again", 4, 0, "grant-officer");
    let hand = json!({"name":"hand_over","arguments":{"comment":"words","digest":text,
        "body":"A duplicate result.","attempt":"lost-1"}});
    let late = mcp_run(&w, &thread, GROK, &[hand]);
    assert_eq!(late[0]["isError"], true, "main already answered");
    let view = w.show();
    assert_eq!(
        view["message_outcomes"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|o| o["source"] == "words" && o["kind"] != "work")
            .count(),
        1
    );
}

#[test]
fn a_main_reply_without_a_digest_leaves_the_amended_input_for_the_next_officer() {
    for opened in [false, true] {
        let mut w = Workspace::new();
        let (thread, _, original) = trial(&mut w, 4, 0);
        w.apply(
            "amend",
            "commander",
            json!({"operation":"amend","thread":thread,"comment":"words","body":"Please deliver the corrected change."}),
        );
        let corrected = digest(&w, "words");
        assert_ne!(corrected, original);
        let wake = json!({"name":"wake","arguments":{
            "comment":"words","digest":corrected,"attempt":"correction"}});
        if opened {
            let open = json!({"name":"open_work","arguments":{
                "mission":"ws-request-mission","mission_revision":"1",
                "title":"Corrected work","requirements":"1. Counterexample: Nothing changes.\n2. The file changes.",
                "consumer":"worker-b","comment":"words","digest":corrected,"attempt":"correction"}});
            let out = mcp_run(&w, &thread, GROK, &[wake.clone(), open]);
            assert_eq!(mcp_data(&out[1])["result"]["kind"], "work");
        }
        seat_loop(&w, "lock", json!({"stand_in_lock":"grant-officer"}));
        crate::delivery::install_main(&w, "worker-b", "commission-restored", "bind-restored");
        w.apply(
            "unversioned",
            "worker-b",
            json!({"operation":"comment","thread":thread,"body":"Reply to the original request.",
                "in_reply_to":"words","outcome":"answered"}),
        );
        let said = || {
            let first = w.show_in_view("commander", "first");
            first["recent"]["said"]
                .as_array()
                .unwrap()
                .iter()
                .find(|item| item["id"] == "words")
                .unwrap()
                .clone()
        };
        assert!(said()["answer"].is_null());
        assert_eq!(said()["owner"], "worker-b");
        w.apply(
            "vacate-again",
            "commander",
            json!({"operation":"revoke_commission","commission":"commission-restored","reason":"Return to stand-in"}),
        );
        unlock(&w, "unlock-again", 4, 0, "grant-officer");
        let view = w.show();
        let latest = &view["main_brief"]["officer"]["latest"];
        assert_eq!(latest["digest"], corrected);
        assert_eq!(latest["settled"], false);
        if !opened {
            let out = mcp_run(&w, &thread, GROK, &[wake]);
            assert_eq!(mcp_data(&out[0])["result"]["state"], "claimed");
        }
        let hand = json!({"name":"hand_over","arguments":{"comment":"words","digest":corrected,
            "body":"Here is the result for the corrected request.","attempt":"correction"}});
        let out = mcp_run(&w, &thread, GROK, &[hand]);
        let receipt = mcp_data(&out[0]);
        let view = w.show();
        let latest = &view["main_brief"]["officer"]["latest"];
        assert_eq!(latest["settled"], true);
        assert_eq!(latest["reply"]["comment"], receipt["result"]["comment"]);
        assert_eq!(latest["reply"]["actor"], GROK);
        assert_eq!(said()["answer"]["id"], receipt["result"]["comment"]);
    }
}

#[test]
fn an_amended_input_can_be_woken_after_the_first_work_outcome() {
    let mut w = Workspace::new();
    let (thread, _source, first_digest) = trial(&mut w, 4, 0);
    w.apply(
        "wake-first",
        GROK,
        json!({"operation":"wake","thread":thread,"comment":"words","digest":first_digest}),
    );
    let basis = crate::conversation::thread(&w, &thread)["basis"].clone();
    w.apply(
        "work-first",
        GROK,
        json!({"operation":"work","thread":thread,"basis":basis,
            "mission":"ws-request-mission","mission_revision":1,
            "title":"Draft work","requirements":"1. Counterexample: Nothing changes.\n2. Draft changes.",
            "consumer":"worker-b","session":"worker-a","in_reply_to":"words","wake_key":"wake-first"}),
    );
    w.apply(
        "correct-words",
        "commander",
        json!({"operation":"amend","thread":thread,"comment":"words","body":"Please make the corrected disposable change."}),
    );
    let corrected = digest(&w, "words");
    assert_ne!(corrected, first_digest);
    let woke = w.apply(
        "wake-corrected",
        GROK,
        json!({"operation":"wake","thread":thread,"comment":"words","digest":corrected}),
    );
    assert_eq!(woke["result"]["state"], "claimed");
}

#[test]
fn mcp_attempts_distinguish_tenure_and_amended_digests() {
    let mut w = Workspace::new();
    let (thread, _source, text) = trial(&mut w, 4, 0);
    let wake = |digest: &str, attempt: &str| json!({"name":"wake","arguments":{"comment":"words","digest":digest,"attempt":attempt}});
    let out = mcp_run(&w, &thread, GROK, &[wake(&text, "1")]);
    assert_eq!(mcp_data(&out[0])["result"]["state"], "claimed");
    seat_loop(&w, "lock", json!({"stand_in_lock":"grant-officer"}));
    unlock(&w, "unlock-again", 4, 0, "grant-officer");
    let out = mcp_run(&w, &thread, GROK, &[wake(&text, "2")]);
    assert_eq!(mcp_data(&out[0])["result"]["state"], "claimed");
    let open = |digest: &str, attempt: &str| {
        json!({"name":"open_work","arguments":{
            "mission":"ws-request-mission","mission_revision":"1",
            "title":"Tenure work","requirements":"1. Counterexample: Nothing changes.\n2. Tenure work changes.",
            "consumer":"worker-b","comment":"words","digest":digest,"attempt":attempt}})
    };
    let late_hand = json!({"name":"hand_over","arguments":{
        "comment":"words","digest":text,"body":"Old response.","attempt":"1"}});
    let old = mcp_run(&w, &thread, GROK, &[open(&text, "1"), late_hand]);
    assert_eq!(
        (&old[0]["isError"], &old[1]["isError"]),
        (&json!(true), &json!(true))
    );
    let first = mcp_run(&w, &thread, GROK, &[open(&text, "2"), open(&text, "2")]);
    let task1 = mcp_data(&first[0])["result"]["object"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(mcp_data(&first[1])["result"]["object"], task1);
    w.apply(
        "amend",
        "commander",
        json!({"operation":"amend","thread":thread,"comment":"words","body":"Please make the amended change."}),
    );
    let corrected = digest(&w, "words");
    let out = mcp_run(&w, &thread, GROK, &[wake(&corrected, "3")]);
    assert_eq!(mcp_data(&out[0])["result"]["state"], "claimed");
    let delayed = mcp_run(&w, &thread, GROK, &[open(&text, "3")]);
    assert_eq!(
        delayed[0]["isError"], true,
        "old input used the corrected wake: {}",
        delayed[0]
    );
    let second = mcp_run(
        &w,
        &thread,
        GROK,
        &[open(&corrected, "3"), open(&corrected, "3")],
    );
    assert_eq!(mcp_data(&second[0]), mcp_data(&second[1]));
    let task2 = mcp_data(&second[0])["result"]["object"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_ne!(task1, task2);
    let view = w.show();
    for (task, version) in [(task1, text), (task2, corrected)] {
        let link = view["message_outcomes"]
            .as_array()
            .unwrap()
            .iter()
            .find(|o| o["source"] == "words" && o["kind"] == "work" && o["reference"] == task)
            .unwrap();
        assert_eq!(link["digest"], version);
    }
}

#[test]
fn a_main_work_outcome_without_digest_spends_an_amended_input_only_after_the_amendment() {
    let mut w = Workspace::new();
    let (thread, _source, _text) = trial(&mut w, 4, 0);
    w.apply(
        "amend-before-work",
        "commander",
        json!({"operation":"amend","thread":thread,"comment":"words","body":"Please make the corrected change."}),
    );
    let corrected = digest(&w, "words");
    w.apply(
        "pending",
        GROK,
        json!({"operation":"wake","thread":thread,"comment":"words","digest":corrected}),
    );
    let basis = crate::conversation::thread(&w, &thread)["basis"].clone();
    w.apply(
        "commander-work",
        "commander",
        json!({"operation":"work","thread":thread,"basis":basis,
            "mission":"ws-request-mission","mission_revision":1,
            "title":"Commander work","requirements":"1. Counterexample: Nothing changes.\n2. The file changes.",
            "consumer":"worker-b","session":"worker-a","in_reply_to":"words"}),
    );
    let basis = crate::conversation::thread(&w, &thread)["basis"].clone();
    w.reject(
        "late-work",
        GROK,
        json!({"operation":"work","thread":thread,"basis":basis,"wake_key":"pending",
            "mission":"ws-request-mission","mission_revision":1,
            "title":"Late work","requirements":"1. Counterexample: Nothing changes.\n2. The file changes.",
            "consumer":"worker-b","session":"worker-a","in_reply_to":"words"}),
    );
    seat_loop(&w, "lock", json!({"stand_in_lock":"grant-officer"}));
    unlock(&w, "unlock-again", 4, 0, "grant-officer");
    w.reject(
        "fresh-tenure-cannot-reclaim-spent-input",
        GROK,
        json!({"operation":"wake","thread":thread,"comment":"words","digest":corrected}),
    );
    let view = w.show();
    let links = view["message_outcomes"].as_array().unwrap();
    assert_eq!(
        links
            .iter()
            .filter(|o| o["kind"] == "work" && o["source"] == "words")
            .count(),
        1
    );
}

#[test]
fn a_stand_in_promise_cannot_answer_an_input_and_a_seated_main_restores_ordinary_replies() {
    let mut w = Workspace::new();
    let (thread, _source, text) = trial(&mut w, 4, 0);
    w.reject(
        "standin-promise",
        GROK,
        json!({"operation":"promise","thread":thread,"source":"words","body":"Deferred check.",
            "deadline":"2030-01-01T00:00:00Z"}),
    );
    w.apply(
        "wake-first",
        GROK,
        json!({"operation":"wake","thread":thread,"comment":"words","digest":text}),
    );
    w.apply(
        "words2",
        "commander",
        json!({"operation":"comment","thread":thread,"body":"Second request before the first reply."}),
    );
    w.apply(
        "reply-first", GROK,
        json!({"operation":"comment","thread":thread,"body":"The first result.",
            "in_reply_to":"words","reply_digest":text,"wake_key":"wake-first","outcome":"handed_over"}),
    );
    let proposal = json!({"name":"propose_goal","arguments":{"key":"later","title":"Separate work","intent":"An independent proposal"}});
    let relayed = mcp_run(&w, &thread, GROK, &[proposal]);
    let proposed = mcp_data(&relayed[0]);
    assert_eq!(proposed["actor"], GROK);
    w.apply(
        "stand-in-note",
        GROK,
        json!({"operation":"comment","thread":thread,"body":"An unrelated note."}),
    );
    seat_loop(&w, "lock", json!({"stand_in_lock":"grant-officer"}));
    crate::delivery::install_main(&w, "worker-b", "commission-restored", "bind-restored");
    let owes_second = || {
        w.show()["owed_replies"]
            .as_array()
            .unwrap()
            .iter()
            .any(|o| o["comment"] == "words2" && o["session"] == "worker-b")
    };
    assert!(
        w.show()["owed_replies"]
            .as_array()
            .unwrap()
            .iter()
            .any(|o| o["actor"] == GROK && o["thread"] == thread && o["session"] == "worker-b")
    );
    assert!(owes_second());
    let first = w.show_in_view("commander", "first");
    let rows = first["recent"]["said"].as_array().unwrap();
    let said = |id: &str| rows.iter().find(|row| row["id"] == id).unwrap();
    assert_eq!(said("words")["answer"]["id"], "reply-first");
    assert!(said("words2")["answer"].is_null());
    assert_eq!(said("words2")["owner"], "worker-b");
    w.apply(
        "main-reply",
        "worker-b",
        json!({"operation":"comment","thread":thread,"body":"Main answers.","in_reply_to":"words2","outcome":"answered"}),
    );
    assert!(!owes_second());
    w.apply(
        "worker-outcome",
        "worker-a",
        json!({"operation":"message_outcome","thread":thread,"source":"words2","kind":"answered","reference":"main-reply"}),
    );
}
