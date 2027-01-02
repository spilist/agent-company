use super::grokbot_mcp::{mcp_data, mcp_run};
use super::grokbot_stand_in::{GROK, trial};
use super::*;
use std::{
    io::{BufRead, BufReader},
    process::{Command, Stdio},
};

pub(crate) fn mcp_http_run(
    w: &Workspace,
    thread: &str,
    actor: &str,
    calls: &[Value],
) -> Vec<Value> {
    let token_path = w.directory.path().join(format!(
        "mcp-http-{}-{}-{}.token",
        actor,
        thread,
        calls.len()
    ));
    let mut child = Command::new(env!("CARGO_BIN_EXE_ac"))
        .args(["workspace", "mcp-http", "127.0.0.1:0"])
        .arg(&token_path)
        .arg(&w.endpoint)
        .arg(w.credential(actor))
        .args([thread, "write"])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut line = String::new();
    BufReader::new(child.stdout.take().unwrap())
        .read_line(&mut line)
        .unwrap();
    let url = line
        .split(' ')
        .nth(3)
        .unwrap_or_else(|| panic!("{line}"))
        .to_owned();
    assert!(
        url.starts_with("http://127.0.0.1:") && url.ends_with("/mcp"),
        "{line}"
    );
    let token = std::fs::read_to_string(&token_path)
        .unwrap()
        .trim()
        .to_owned();
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(std::time::Duration::from_secs(30)))
        .build()
        .into();
    let rpc = |method: &str, params: Value| -> Value {
        let mut response = agent
            .post(&url)
            .header("authorization", format!("Bearer {token}"))
            .send_json(json!({"jsonrpc":"2.0","id":1,"method":method,"params":params}))
            .unwrap();
        let text = response.body_mut().read_to_string().unwrap();
        serde_json::from_str::<Value>(&text).unwrap()
    };
    let _ = rpc(
        "initialize",
        json!({"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"fixture","version":"1"}}),
    );
    let out = calls
        .iter()
        .map(|call| rpc("tools/call", call.clone())["result"].clone())
        .collect();
    child.kill().unwrap();
    child.wait().unwrap();
    out
}

fn derived_report(w: &Workspace, thread: &str, task: &str) -> String {
    let out = mcp_run(w, thread, GROK, &[json!({"name":"status"})]);
    let status = mcp_data(&out[0]);
    status["thread"]["derived"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["task"] == task)
        .unwrap_or_else(|| panic!("missing derived task {task}: {status}"))["result"]["report"]
        .as_str()
        .unwrap()
        .to_owned()
}

#[test]
fn the_stdio_and_http_bridges_assess_and_hand_over_reported_work() {
    for use_http in [false, true] {
        let mut w = Workspace::new();
        let (thread, _source, text) = trial(&mut w, 8, 0);
        let wake =
            json!({"name":"wake","arguments":{"comment":"words","digest":text,"attempt":"1"}});
        let woke = mcp_run(&w, &thread, GROK, &[wake]);
        assert_eq!(mcp_data(&woke[0])["result"]["state"], "claimed");
        let open = json!({"name":"open_work","arguments":{
            "mission":"ws-request-mission","mission_revision":"1",
            "title":"Bridge assessment work",
            "requirements":"1. Counterexample: Nothing changes.\n2. The bridge assesses the result.",
            "consumer":"worker-b","comment":"words","digest":text,"attempt":"1"}});
        let made = mcp_data(&mcp_run(&w, &thread, GROK, &[open])[0]);
        let task = made["result"]["object"].as_str().unwrap().to_owned();
        let taken = w.apply(
            "take",
            "worker-a",
            json!({"operation":"take","task":task,"expected":w.basis_for(&task)}),
        );
        let sortie = taken["result"]["key"].as_str().unwrap().to_owned();
        w.apply(
            "report",
            "worker-a",
            json!({"operation":"report","task":task,"expected":w.basis_for(&task),"sortie":sortie,
                "summary":"The disposable target changed.","commit":"b".repeat(40),
                "evidence":[{"reference":"fixture","observation":"Observed the change."}]}),
        );
        let report = derived_report(&w, &thread, &task);
        let assess = json!({"name":"assess","arguments":{
            "task":task,"report":report,"verdict":"accept",
            "summary":"The bridge stand-in checked the reported result.",
            "evidence":[{"reference":"mcp bridge","observation":"Counterexample: Nothing changes.\nRuled out by the member report and the observed bridge result."}]}});
        let hand = json!({"name":"hand_over","arguments":{
            "comment":"words","digest":text,"body":"Bridge result is ready.","attempt":"1"}});
        let out = if use_http {
            mcp_http_run(&w, &thread, GROK, &[assess, hand])
        } else {
            mcp_run(&w, &thread, GROK, &[assess, hand])
        };
        let assessed = mcp_data(&out[0]);
        assert_eq!(assessed["result"]["state"]["phase"], "accepted");
        let handed = mcp_data(&out[1]);
        assert!(handed["result"]["comment"].is_string());
        assert_eq!(handed["result"]["origin"], "commander");
        let view = w.show();
        let row = view["journal"]["tasks"]
            .as_array()
            .unwrap()
            .iter()
            .find(|row| row["id"] == task)
            .unwrap();
        assert_eq!(row["assessments"].as_array().unwrap().len(), 1);
        assert_eq!(row["assessments"][0]["consumer"], GROK);
        let latest = &view["main_brief"]["officer"]["latest"];
        assert_eq!(latest["settled"], true);
        assert_eq!(latest["reply"]["actor"], GROK);
        assert_eq!(handed["result"]["comment"], latest["reply"]["comment"]);
    }
}

#[test]
fn mcp_assessment_checks_evidence_authority_and_replays_committed_verdicts() {
    let mut w = Workspace::new();
    let (thread, _source, text) = trial(&mut w, 8, 0);
    let wake = json!({"name":"wake","arguments":{"comment":"words","digest":text,"attempt":"1"}});
    let woke = mcp_run(&w, &thread, GROK, &[wake]);
    assert_eq!(mcp_data(&woke[0])["result"]["state"], "claimed");
    let open = json!({"name":"open_work","arguments":{
        "mission":"ws-request-mission","mission_revision":"1",
        "title":"Two-condition bridge work",
        "requirements":"1. Counterexample: The first file is missing.\n2. Counterexample: The second file is missing.",
        "consumer":"worker-b","comment":"words","digest":text,"attempt":"1"}});
    let made = mcp_data(&mcp_run(&w, &thread, GROK, &[open])[0]);
    let task = made["result"]["object"].as_str().unwrap().to_owned();
    let taken = w.apply(
        "take",
        "worker-a",
        json!({"operation":"take","task":task,"expected":w.basis_for(&task)}),
    );
    let sortie = taken["result"]["key"].as_str().unwrap().to_owned();
    w.apply(
        "report",
        "worker-a",
        json!({"operation":"report","task":task,"expected":w.basis_for(&task),"sortie":sortie,
            "summary":"Both files are present.","commit":"c".repeat(40),
            "evidence":[{"reference":"fixture","observation":"Observed both files."}]}),
    );
    let report = derived_report(&w, &thread, &task);
    let base = |evidence: Value| {
        json!({"name":"assess","arguments":{
            "task":task,"report":report,"verdict":"accept","summary":"Checked both conditions.",
            "evidence":evidence}})
    };
    for bad in [
        json!({"name":"assess","arguments":{"task":task,"report":report,"verdict":"accept","summary":"x","evidence":[]}}),
        json!({"name":"assess","arguments":{"task":task,"report":report,"verdict":"accept","summary":"x","evidence":[{"reference":"r"}]}}),
        json!({"name":"assess","arguments":{"task":task,"report":report,"verdict":"accept","summary":"x","evidence":[{"reference":"r","observation":"o","extra":"x"}]}}),
        json!({"name":"assess","arguments":{"task":task,"report":report,"verdict":"abstain","summary":"x","evidence":[{"reference":"r","observation":"o"}]}}),
        json!({"name":"assess","arguments":{"task":task,"report":report,"verdict":"accept","summary":"x","expected":{"mission_revision":1,"revision":1,"generation":1},"evidence":[{"reference":"r","observation":"o"}]}}),
    ] {
        let out = mcp_run(&w, &thread, GROK, &[bad]);
        assert_eq!(out[0]["isError"], true, "{}", out[0]);
    }
    let good = base(json!([
        {"reference":"first","observation":"Counterexample: The first file is missing.\nRuled out by reading the first file."},
        {"reference":"second","observation":"Counterexample: The second file is missing.\nRuled out by reading the second file."}
    ]));
    let denied = mcp_run(&w, &thread, "worker-a", std::slice::from_ref(&good));
    assert_eq!(denied[0]["isError"], true, "{}", denied[0]);
    let partial = base(json!([
        {"reference":"first","observation":"Counterexample: The first file is missing.\nRuled out by reading the first file."}
    ]));
    let out = mcp_run(&w, &thread, GROK, &[partial]);
    assert_eq!(out[0]["isError"], true, "{}", out[0]);

    let other = w.apply(
        "other-conversation",
        "commander",
        json!({"operation":"discuss","target":{"kind":"main"},"body":"Another conversation","session":null}),
    )["result"]["thread"]
        .as_str()
        .unwrap()
        .to_owned();
    let other_basis = crate::conversation::thread(&w, &other)["basis"].clone();
    let other_task = w.apply(
        "other-work",
        "commander",
        json!({"operation":"work","thread":other,"basis":other_basis,"mission":"ws-request-mission",
            "mission_revision":1,"title":"Other task",
            "requirements":"1. Counterexample: Other missing.\n2. Other check.",
            "consumer":"worker-b","session":"worker-a"}),
    )["result"]["object"]
        .as_str()
        .unwrap()
        .to_owned();
    let other_take = w.apply(
        "other-take",
        "worker-a",
        json!({"operation":"take","task":other_task,"expected":w.basis_for(&other_task)}),
    );
    let other_sortie = other_take["result"]["key"].as_str().unwrap().to_owned();
    w.apply(
        "other-report",
        "worker-a",
        json!({"operation":"report","task":other_task,"expected":w.basis_for(&other_task),
            "sortie":other_sortie,"summary":"Other file present.","commit":"d".repeat(40),
            "evidence":[{"reference":"fixture","observation":"Observed other file."}]}),
    );
    let other_report = w.show()["journal"]["tasks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["id"] == other_task)
        .unwrap()["latest_report"]
        .as_str()
        .unwrap()
        .to_owned();
    let foreign = json!({"name":"assess","arguments":{
        "task":other_task,"report":other_report,"verdict":"accept","summary":"Foreign task.",
        "evidence":[{"reference":"fixture","observation":"Counterexample: Other missing.\nRuled out by reading it."}]}});
    let out = mcp_run(&w, &thread, GROK, &[foreign]);
    assert_eq!(out[0]["isError"], true, "{}", out[0]);
    assert!(
        out[0]["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("not work made from this connected thread"),
        "{}",
        out[0]
    );

    w.apply(
        "register-c",
        "commander",
        json!({"operation":"register","session":"worker-c","engine":"codex",
            "provider_session":"fixture-c","label":"worker-c"}),
    );
    let basis = crate::conversation::thread(&w, &thread)["basis"].clone();
    let raw_task = w.apply(
        "never-main-work",
        "commander",
        json!({"operation":"work","thread":thread,"basis":basis,"mission":"ws-request-mission",
            "mission_revision":1,"title":"Never-main consumer",
            "requirements":"1. Counterexample: Never-main missing.\n2. Never-main check.",
            "consumer":"worker-c","session":"worker-a"}),
    )["result"]["object"]
        .as_str()
        .unwrap()
        .to_owned();
    let raw_take = w.apply(
        "never-main-take",
        "worker-a",
        json!({"operation":"take","task":raw_task,"expected":w.basis_for(&raw_task)}),
    );
    let raw_sortie = raw_take["result"]["key"].as_str().unwrap().to_owned();
    w.apply(
        "never-main-report",
        "worker-a",
        json!({"operation":"report","task":raw_task,"expected":w.basis_for(&raw_task),
            "sortie":raw_sortie,"summary":"Never-main file present.","commit":"e".repeat(40),
            "evidence":[{"reference":"fixture","observation":"Observed the never-main file."}]}),
    );
    let raw_report = derived_report(&w, &thread, &raw_task);
    let wrong_seat = json!({"name":"assess","arguments":{
        "task":raw_task,"report":raw_report,"verdict":"accept","summary":"Wrong seat.",
        "evidence":[{"reference":"fixture","observation":"Counterexample: Never-main missing.\nRuled out by reading it."}]}});
    let out = mcp_run(&w, &thread, GROK, &[wrong_seat]);
    assert_eq!(out[0]["isError"], true, "{}", out[0]);

    let accepted = mcp_run(&w, &thread, GROK, &[good.clone(), good.clone()]);
    let receipt = mcp_data(&accepted[0]);
    assert_eq!(receipt["result"]["state"]["phase"], "accepted");
    assert_eq!(mcp_data(&accepted[1]), receipt);
    w.stop();
    w.start();
    let replayed = mcp_run(&w, &thread, GROK, std::slice::from_ref(&good));
    assert_eq!(mcp_data(&replayed[0]), receipt);
    let view = w.show();
    let row = view["journal"]["tasks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["id"] == task)
        .unwrap();
    assert_eq!(row["assessments"].as_array().unwrap().len(), 1);
    w.apply(
        "revise-after-assess",
        "commander",
        json!({"operation":"revise","task":task,"expected":w.basis_for(&task),
            "title":"Two-condition bridge work revised",
            "requirements":"1. Counterexample: The first file is missing.\n2. Counterexample: The second file is missing.",
            "consumer":"worker-b","reason":"Exercise changed expected basis."}),
    );
    let revised = mcp_run(&w, &thread, GROK, &[good]);
    assert_eq!(revised[0]["isError"], true, "{}", revised[0]);
    let refusal = revised[0]["content"][0]["text"].as_str().unwrap();
    assert!(
        !refusal.contains("already identifies different input"),
        "{refusal}"
    );
    let view = w.show();
    let row = view["journal"]["tasks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["id"] == task)
        .unwrap();
    assert_eq!(row["assessments"].as_array().unwrap().len(), 1);

    let basis = crate::conversation::thread(&w, &thread)["basis"].clone();
    let reject_task = w.apply(
        "reject-task",
        "commander",
        json!({"operation":"work","thread":thread,"basis":basis,"mission":"ws-request-mission",
            "mission_revision":1,"title":"Reject review",
            "requirements":"1. Counterexample: Reject item missing.\n2. Check it.",
            "consumer":"worker-b","session":"worker-a"}),
    )["result"]["object"]
        .as_str()
        .unwrap()
        .to_owned();
    let reject_take = w.apply(
        "reject-take",
        "worker-a",
        json!({"operation":"take","task":reject_task,"expected":w.basis_for(&reject_task)}),
    );
    let reject_sortie = reject_take["result"]["key"].as_str().unwrap().to_owned();
    w.apply(
        "reject-report",
        "worker-a",
        json!({"operation":"report","task":reject_task,"expected":w.basis_for(&reject_task),
            "sortie":reject_sortie,"summary":"Reject item needs another look.","commit":"f".repeat(40),
            "evidence":[{"reference":"fixture","observation":"Observed missing detail."}]}),
    );
    let reject_report = derived_report(&w, &thread, &reject_task);
    let reject = json!({"name":"assess","arguments":{
        "task":reject_task,"report":reject_report,"verdict":"reject","summary":"Needs rework.",
        "evidence":[{"reference":"fixture","observation":"Observed missing detail."}]}});
    let rejected = mcp_run(&w, &thread, GROK, &[reject.clone(), reject.clone()]);
    let reject_receipt = mcp_data(&rejected[0]);
    assert_eq!(reject_receipt["result"]["state"]["phase"], "ready");
    assert_eq!(mcp_data(&rejected[1]), reject_receipt);
    w.stop();
    w.start();
    let replayed = mcp_run(&w, &thread, GROK, &[reject]);
    assert_eq!(mcp_data(&replayed[0]), reject_receipt);
    let view = w.show();
    let row = view["journal"]["tasks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["id"] == reject_task)
        .unwrap();
    assert_eq!(row["assessments"].as_array().unwrap().len(), 1);
}

#[test]
fn mcp_assesses_follow_up_work_from_a_task_thread() {
    let mut w = Workspace::new();
    let (thread, _, _) = trial(&mut w, 8, 0);
    let basis = crate::conversation::thread(&w, &thread)["basis"].clone();
    let parent = w.apply("parent-work", "commander", json!({
        "operation":"work", "thread":thread, "basis":basis,
        "mission":"ws-request-mission", "mission_revision":1,
        "title":"Parent", "requirements":"1. Counterexample: Parent missing.\n2. Observe parent.",
        "consumer":"worker-b", "session":"worker-a"
    }))["result"]["object"].as_str().unwrap().to_owned();
    let basis = crate::conversation::thread(&w, &parent)["basis"].clone();
    let task = w.apply("follow-up-work", "commander", json!({
        "operation":"work", "thread":parent, "basis":basis,
        "mission":"ws-request-mission", "mission_revision":1,
        "title":"Follow-up", "requirements":"1. Counterexample: Follow-up missing.\n2. Observe follow-up.",
        "consumer":"worker-b", "session":"worker-a"
    }))["result"]["object"].as_str().unwrap().to_owned();
    let sortie = w.apply(
        "follow-up-take",
        "worker-a",
        json!({
            "operation":"take", "task":task, "expected":w.basis_for(&task)
        }),
    )["result"]["key"]
        .as_str()
        .unwrap()
        .to_owned();
    let report = w.apply(
        "follow-up-report",
        "worker-a",
        json!({
            "operation":"report", "task":task, "expected":w.basis_for(&task), "sortie":sortie,
            "summary":"Follow-up present.", "commit":"f".repeat(40),
            "evidence":[{"reference":"fixture", "observation":"Observed follow-up."}]
        }),
    )["result"]["key"]
        .as_str()
        .unwrap()
        .to_owned();
    let out = mcp_run(
        &w,
        &parent,
        GROK,
        &[json!({"name":"assess", "arguments":{
            "task":task, "report":report, "verdict":"accept", "summary":"Checked follow-up.",
            "evidence":[{"reference":"fixture", "observation":"Counterexample: Follow-up missing.\nRuled out by observing it."}]
        }})],
    );
    assert_eq!(mcp_data(&out[0])["result"]["state"]["phase"], "accepted");
}
