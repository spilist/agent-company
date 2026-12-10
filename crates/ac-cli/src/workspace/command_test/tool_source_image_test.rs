use super::*;

#[test]
fn large_captured_image_reaches_only_the_assigned_worker() {
    let (mut w, transcript) = fixture::transcript_fixture();
    let image = "A".repeat(800_000);
    let command = "open work for the attached picture";
    let user = json!({"uuid":"input","parentUuid":null,"sessionId":"fixture-worker-b","timestamp":"2026-12-10T00:00:00Z","type":"user","isSidechain":false,"promptSource":"typed","origin":{"kind":"human"},"message":{"role":"user","content":[{"type":"text","text":"Read this picture"},{"type":"image","source":{"type":"base64","media_type":"image/png","data":image}}]}});
    let tool = json!({"uuid":"tool-row","parentUuid":"input","sessionId":"fixture-worker-b","timestamp":"2026-12-10T00:00:01Z","type":"assistant","isSidechain":false,"message":{"role":"assistant","content":[{"type":"tool_use","id":"tool-image","name":"Bash","input":{"command":command}}]}});
    std::fs::write(&transcript, format!("{user}\n{tool}\n")).unwrap();
    w.start();
    fixture::enroll(&w, "stranger", "worker-c", "codex");
    fixture::bind_main(&w, "bind-b");
    let key = std::fs::read_to_string(w.credential("worker-b")).unwrap();
    let http = fixture::http();
    let receipt = fixture::observe(&w, &http, &key, "tool-image", &transcript, command);
    let result = w.command("tool-open-image", "worker-b", json!({"operation":"open","title":"Picture","body":"Inspect","requirements":"Read picture","consumer":"worker-b","session":"worker-a"})).env("AC_WORK_SOURCE_RECEIPT",receipt["token"].as_str().unwrap()).output().unwrap();
    assert!(result.status.success());
    let task = "ws-tool-open-image-task";
    let started = std::time::Instant::now();
    let worker_key = std::fs::read_to_string(w.credential("worker-a")).unwrap();
    let source: Value = loop {
        let mut response = http
            .get(format!("{}/api/task-sources/{task}?offset=0", w.endpoint))
            .header("authorization", format!("Bearer {}", worker_key.trim()))
            .call()
            .unwrap();
        assert!(response.status().is_success());
        let source: Value = response.body_mut().read_json().unwrap();
        if source["state"] != "pending" {
            break source;
        }
        assert!(started.elapsed() < std::time::Duration::from_secs(30));
        std::thread::sleep(std::time::Duration::from_millis(100));
    };
    assert_eq!(source["state"], "partial");
    assert_eq!(source["messages"][0]["content"][1]["source"]["data"], image);
    let foreign_key = std::fs::read_to_string(w.credential("worker-c")).unwrap();
    let denied = http
        .get(format!("{}/api/task-sources/{task}?offset=0", w.endpoint))
        .header("authorization", format!("Bearer {}", foreign_key.trim()))
        .call()
        .unwrap();
    assert!(!denied.status().is_success());
}
