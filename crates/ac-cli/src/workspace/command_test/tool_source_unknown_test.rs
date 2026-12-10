use super::*;
use std::time::{Duration, Instant};

#[test]
fn late_initial_unknown_never_substitutes_an_older_human_after_reassignment() {
    let (mut w, transcript) = transcript_fixture();
    let old = "Private earlier statement must not become the new notice.";
    let command = "open a task then wait";
    let human = json!({"uuid":"old-input","parentUuid":null,"sessionId":"fixture-worker-b","timestamp":"2026-12-10T00:00:00Z","type":"user","isSidechain":false,"promptSource":"typed","origin":{"kind":"human"},"message":{"role":"user","content":old}});
    let sdk = json!({"uuid":"new-input","parentUuid":"old-input","sessionId":"fixture-worker-b","timestamp":"2026-12-10T00:00:01Z","type":"user","isSidechain":false,"promptSource":"sdk","entrypoint":"sdk-cli","message":{"role":"user","content":"unverified newest input"}});
    std::fs::write(&transcript, format!("{human}\n{sdk}\n")).unwrap();
    w.start();
    enroll(&w, "unknown-worker", "worker-d", "claude");
    bind_main(&w, "unknown-bind");
    w.apply("unknown-grant", "commander", json!({"operation":"grant","session":"worker-d","scope":{"kind":"company"},"capabilities":["work"],"source":w.show()["comments"][0]["source"],"reason":"Fixture work authority"}));
    let http = http();
    let main_key = std::fs::read_to_string(w.credential("worker-b")).unwrap();
    let worker_key = std::fs::read_to_string(w.credential("worker-d")).unwrap();
    let receipt = observe(&w, &http, &main_key, "unknown-tool", &transcript, command);
    let task = "ws-unknown-late-task";
    let open = json!({"operation":"open","title":"Task","body":"Details","requirements":"Do it","consumer":"worker-b","session":"worker-d"});
    assert!(
        w.command("unknown-late", "worker-b", open)
            .env("AC_WORK_SOURCE_RECEIPT", receipt["token"].as_str().unwrap())
            .output()
            .unwrap()
            .status
            .success()
    );
    let basis = thread(&w, task)["basis"]["task"]["expected"].clone();
    w.apply(
        "unknown-take",
        "worker-d",
        json!({"operation":"take","task":task,"expected":basis}),
    );
    let mut timeout = http
        .post(format!("{}/api/task-sources/{task}/timeout", w.endpoint))
        .header("authorization", format!("Bearer {}", worker_key.trim()))
        .send_json(json!({}))
        .unwrap();
    let timed: Value = timeout.body_mut().read_json().unwrap();
    assert_eq!(timed["state"], "pending");
    assert_eq!(timed["followups"][0]["state"], "unknown");
    let route = thread(&w, task);
    w.apply("unknown-route-main", "worker-b", json!({"operation":"assign","thread":task,"session":"worker-b","generation":route["generation"],"expected":route["basis"]["task"]["expected"],"reason":"Return to main"}));
    let basis = thread(&w, task)["basis"]["task"]["expected"].clone();
    let sortie = w.apply(
        "unknown-main-take",
        "worker-b",
        json!({"operation":"take","task":task,"expected":basis}),
    )["result"]["key"]
        .clone();
    let report = || json!({"operation":"report","task":task,"sortie":sortie,"expected":thread(&w,task)["basis"]["task"]["expected"],"summary":"Newest input origin remains unknown.","evidence":[{"reference":"test","observation":"Unknown acknowledged"}]});
    w.reject("unknown-before-source", "worker-b", report());
    let tool = json!({"uuid":"unknown-tool-row","parentUuid":"new-input","sessionId":"fixture-worker-b","timestamp":"2026-12-10T00:00:02Z","type":"assistant","isSidechain":false,"message":{"role":"assistant","content":[{"type":"tool_use","id":"unknown-tool","name":"Bash","input":{"command":command}}]}});
    append_tool(&transcript, &tool);
    let read = || read_sources(&w, &http, &main_key, task);
    let started = Instant::now();
    let notice = loop {
        let page = read();
        if page["state"] == "partial"
            && page["followups"].as_array().is_some_and(|items| {
                items.iter().any(|f| {
                    f["recipient"] == "worker-b" && f["state"] == "unknown" && f["head"].is_string()
                })
            })
        {
            assert!(page["nearest_verified_input"].is_null());
            break page["followups"]
                .as_array()
                .unwrap()
                .iter()
                .find(|f| f["recipient"] == "worker-b" && f["state"] == "unknown")
                .unwrap()
                .clone();
        }
        assert!(
            started.elapsed() < Duration::from_secs(20),
            "initial source did not resolve as unknown: {page}"
        );
        std::thread::sleep(Duration::from_millis(100));
    };
    w.reject("unknown-before-ack", "worker-b", report());
    assert!(claim_text(
        &w,
        &http,
        &main_key,
        "fixture-worker-b",
        |body| {
            assert!(
                !body.contains(old),
                "older human text must not be substituted"
            );
            body.contains("unknown")
        }
    ));
    w.reject("unknown-after-handoff", "worker-b", report());
    let detail = read_followup(&w, task, "worker-b", &notice);
    assert_eq!(detail["state"], "unknown");
    assert!(detail["source"].is_null());
    assert!(!detail.to_string().contains(old));
    ack_followup(&w, task, "worker-b", &detail);
    w.apply("unknown-after-ack", "worker-b", report());
}
