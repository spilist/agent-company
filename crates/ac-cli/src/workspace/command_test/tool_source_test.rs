use super::*;

#[test]
fn hook_receipt_binds_compound_tool_opens_once_and_closes() {
    use crate::success;
    use sha2::{Digest, Sha256};
    use std::io::Write;
    use std::process::Command;
    let mut w = Workspace::new();
    w.stop();
    let projects = w.directory.path().join("provider/projects/fixture");
    std::fs::create_dir_all(&projects).unwrap();
    let transcript = projects.join("fixture-worker-b.jsonl");
    let prompt = "The dashboard icon toggles like a switch; find revised wording.";
    let command = "write first request; open first; write second request; open second";
    let mut rows = vec![
        json!({"uuid":"human-input","parentUuid":null,"sessionId":"fixture-worker-b","timestamp":"2026-12-10T00:00:00Z","type":"user","isSidechain":false,"promptSource":"typed","origin":{"kind":"human"},"message":{"role":"user","content":prompt}}),
    ];
    let mut parent = "human-input".to_owned();
    for index in 0..50 {
        let id = format!("input-{index}");
        rows.push(json!({"uuid":id,"parentUuid":parent,"sessionId":"fixture-worker-b","timestamp":"2026-12-10T00:00:00Z","type":"user","isSidechain":false,"promptSource":"typed","origin":{"kind":"human"},"message":{"role":"user","content":format!("additional input {index}")}}));
        parent = id;
    }
    rows.push(json!({"uuid":"tool-row","parentUuid":parent,"sessionId":"fixture-worker-b","timestamp":"2026-12-10T00:00:01Z","type":"assistant","isSidechain":false,"message":{"role":"assistant","content":[{"type":"tool_use","id":"tool-one","name":"Bash","input":{"command":command}}]}}));
    std::fs::write(
        &transcript,
        rows.iter().map(|r| format!("{r}\n")).collect::<String>(),
    )
    .unwrap();
    w.start();
    w.apply("stranger", "commander", json!({"operation":"register","session":"worker-c","engine":"codex","provider_session":"fixture-worker-c","label":"worker-c"}));
    assert!(
        Command::new(env!("CARGO_BIN_EXE_ac"))
            .args(["workspace", "key"])
            .arg(&w.store)
            .arg("worker-c")
            .output()
            .unwrap()
            .status
            .success()
    );
    w.apply("followup-worker", "commander", json!({"operation":"register","session":"worker-d","engine":"claude","provider_session":"fixture-worker-d","label":"worker-d"}));
    assert!(
        Command::new(env!("CARGO_BIN_EXE_ac"))
            .args(["workspace", "key"])
            .arg(&w.store)
            .arg("worker-d")
            .output()
            .unwrap()
            .status
            .success()
    );
    start(&w);
    w.apply("bind-b", "worker-b", binding(1, "worker-b"));
    let key = std::fs::read_to_string(w.credential("worker-b")).unwrap();
    let http: ureq::Agent = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .build()
        .into();
    let mut registered = http.post(format!("{}/api/tool-observations",w.endpoint))
        .header("authorization", format!("Bearer {}",key.trim()))
        .send_json(json!({"session":"fixture-worker-b","tool":"tool-one","transcript":transcript,"command_digest":Sha256::digest(command.as_bytes()).iter().map(|b|format!("{b:02x}")).collect::<String>()})).unwrap();
    assert!(registered.status().is_success());
    let result: Value = registered.body_mut().read_json().unwrap();
    let token = result["token"].as_str().unwrap();
    let open = json!({"operation":"open","title":"Task","body":"Details","requirements":"Do it","consumer":"worker-b","session":"worker-a"});
    let output = w
        .command("tool-open", "worker-b", open.clone())
        .env("AC_WORK_SOURCE_RECEIPT", token)
        .output()
        .unwrap();
    assert!(output.status.success());
    let second = w
        .command("tool-open-two", "worker-b", open.clone())
        .env("AC_WORK_SOURCE_RECEIPT", token)
        .output()
        .unwrap();
    assert!(second.status.success());
    let mut followup_open = open.clone();
    followup_open["session"] = json!("worker-d");
    let third = w
        .command("tool-open-followup", "worker-b", followup_open)
        .env("AC_WORK_SOURCE_RECEIPT", token)
        .output()
        .unwrap();
    assert!(third.status.success());
    let replay = w
        .command("tool-open", "worker-b", open.clone())
        .output()
        .unwrap();
    assert!(replay.status.success());
    let db = Connection::open(w.store.join("journal.sqlite3")).unwrap();
    assert_eq!(
        db.query_row(
            "SELECT count(*) FROM workspace_tool_claims WHERE task='ws-tool-open-task'",
            [],
            |r| r.get::<_, i64>(0)
        )
        .unwrap(),
        1
    );
    drop(db);
    let read = |task: &str| -> Value {
        let mut response = http
            .get(format!("{}/api/task-sources/{task}?offset=0", w.endpoint))
            .header("authorization", format!("Bearer {}", key.trim()))
            .call()
            .unwrap();
        assert!(response.status().is_success());
        response.body_mut().read_json().unwrap()
    };
    let started = std::time::Instant::now();
    let wait = |task: &str| loop {
        let value = read(task);
        if value["state"] != "pending" {
            break value;
        }
        assert!(started.elapsed() < std::time::Duration::from_secs(20));
        std::thread::sleep(std::time::Duration::from_millis(100));
    };
    let first = wait("ws-tool-open-task");
    assert_eq!(first["state"], "ready", "{first}");
    assert_eq!(first["messages"][0]["content"][0]["text"], prompt);
    assert_eq!(first["request_identification"], "unknown");
    assert_eq!(first["nearest_verified_input"]["event"], "input-49");
    assert_eq!(first["next_offset"], 50);
    let all = success(
        Command::new(env!("CARGO_BIN_EXE_ac"))
            .args(["workspace", "task-sources", &w.endpoint])
            .arg(w.credential("worker-b"))
            .arg("ws-tool-open-task")
            .output()
            .unwrap(),
    );
    assert_eq!(all["pages"].as_array().unwrap().len(), 2);
    assert_eq!(
        all["pages"][1]["messages"][0]["content"][0]["text"],
        "additional input 49"
    );
    assert_eq!(all["pages"][0]["coverage"], all["pages"][1]["coverage"]);
    // The Bash invocation is still open while its assigned worker reads context. This
    // exercises open → start worker → wait without requiring PostToolUse to fire first.
    let worker = success(
        Command::new(env!("CARGO_BIN_EXE_ac"))
            .args(["workspace", "task-sources", &w.endpoint])
            .arg(w.credential("worker-a"))
            .arg("ws-tool-open-task")
            .output()
            .unwrap(),
    );
    assert_eq!(worker["state"], "partial");
    assert_eq!(worker["pages"][0]["earlier_access_incomplete"], true);
    assert_eq!(
        worker["pages"][0]["nearest_verified_input"]["event"],
        "input-49"
    );
    assert_eq!(worker["pages"][0]["messages"].as_array().unwrap().len(), 1);
    assert_eq!(
        worker["pages"][0]["messages"][0]["content"][0]["text"],
        "additional input 49"
    );
    let second = wait("ws-tool-open-two-task");
    assert_eq!(second["state"], "ready", "{second}");
    assert_eq!(first["head"], second["head"]);
    assert_eq!(second["messages"][0]["content"][0]["text"], prompt);
    let other = std::fs::read_to_string(w.credential("worker-c")).unwrap();
    let denied = http
        .get(format!(
            "{}/api/task-sources/ws-tool-open-task?offset=0",
            w.endpoint
        ))
        .header("authorization", format!("Bearer {}", other.trim()))
        .call()
        .unwrap();
    assert!(!denied.status().is_success());
    let task = "ws-tool-open-followup-task";
    let _ = wait(task);
    w.apply("followup-grant", "commander", json!({"operation":"grant","session":"worker-d","scope":{"kind":"company"},"capabilities":["work"],"source":w.show()["comments"][0]["source"],"reason":"Fixture work authority"}));
    let basis = thread(&w, task)["basis"]["task"]["expected"].clone();
    let sortie = w.apply(
        "followup-take",
        "worker-d",
        json!({"operation":"take","task":task,"expected":basis}),
    )["result"]["key"]
        .clone();
    assert!(
        http.post(format!("{}/api/tool-observations/close", w.endpoint))
            .header("authorization", format!("Bearer {}", key.trim()))
            .send_json(json!({"session":"fixture-worker-b","tool":"tool-one"}))
            .unwrap()
            .status()
            .is_success()
    );
    let correction = "Later correction: keep the icon toggling.";
    let later_command = "observe later correction";
    let later_rows = [
        json!({"uuid":"later-input","parentUuid":"tool-row","sessionId":"fixture-worker-b","timestamp":"2026-12-10T00:01:00Z","type":"user","isSidechain":false,"promptSource":"typed","origin":{"kind":"human"},"message":{"role":"user","content":correction}}),
        json!({"uuid":"later-tool-row","parentUuid":"later-input","sessionId":"fixture-worker-b","timestamp":"2026-12-10T00:01:01Z","type":"assistant","isSidechain":false,"message":{"role":"assistant","content":[{"type":"tool_use","id":"tool-two","name":"Bash","input":{"command":later_command}}]}}),
    ];
    let mut file = std::fs::OpenOptions::new()
        .append(true)
        .open(&transcript)
        .unwrap();
    for row in later_rows {
        writeln!(file, "{row}").unwrap();
    }
    drop(file);
    let later = http.post(format!("{}/api/tool-observations",w.endpoint)).header("authorization", format!("Bearer {}",key.trim())).send_json(json!({"session":"fixture-worker-b","tool":"tool-two","transcript":transcript,"command_digest":Sha256::digest(later_command.as_bytes()).iter().map(|b|format!("{b:02x}")).collect::<String>()})).unwrap();
    assert!(later.status().is_success());
    let report = |sortie: &Value| json!({"operation":"report","task":task,"sortie":sortie,"expected":thread(&w,task)["basis"]["task"]["expected"],"summary":"Done","evidence":[{"reference":"test","observation":"Verified"}]});
    w.reject("before-followup", "worker-d", report(&sortie));
    let started = std::time::Instant::now();
    loop {
        let source = read(task);
        if source["followups"]
            .as_array()
            .unwrap()
            .iter()
            .any(|f| f["state"] == "ready" && f["recipient"] == "worker-d")
        {
            break;
        }
        assert!(
            started.elapsed() < std::time::Duration::from_secs(20),
            "follow-up did not become ready: {source}"
        );
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    let route = thread(&w, task);
    w.apply("move-followup", "worker-b", json!({"operation":"assign","thread":task,"session":"worker-a","generation":route["generation"],"expected":route["basis"]["task"]["expected"],"reason":"Test reassignment"}));
    assert!(
        read(task)["followups"]
            .as_array()
            .unwrap()
            .iter()
            .any(|f| f["recipient"] == "worker-d" && f["acknowledged"] != true)
    );
    let route = thread(&w, task);
    w.apply("restore-followup", "worker-b", json!({"operation":"assign","thread":task,"session":"worker-d","generation":route["generation"],"expected":route["basis"]["task"]["expected"],"reason":"Restore assignee"}));
    let basis = thread(&w, task)["basis"]["task"]["expected"].clone();
    let resumed = w.apply(
        "followup-retake",
        "worker-d",
        json!({"operation":"take","task":task,"expected":basis}),
    )["result"]["key"]
        .clone();
    let worker_key = std::fs::read_to_string(w.credential("worker-d")).unwrap();
    let mut delivered = false;
    for _ in 0..3 {
        let mut response = http
            .post(format!("{}/api/hook-claims", w.endpoint))
            .header("authorization", format!("Bearer {}", worker_key.trim()))
            .send_json(json!({"session":"fixture-worker-d"}))
            .unwrap();
        let value: Value = response.body_mut().read_json().unwrap();
        if value["text"]
            .as_str()
            .is_some_and(|s| s.contains(correction))
        {
            delivered = true;
            break;
        }
    }
    assert!(delivered, "worker must receive the exact later input");
    w.apply("after-followup", "worker-d", report(&resumed));
    let after = w
        .command("late-tool-open", "worker-b", open)
        .env("AC_WORK_SOURCE_RECEIPT", token)
        .output()
        .unwrap();
    assert!(after.status.success());
    let db = Connection::open(w.store.join("journal.sqlite3")).unwrap();
    assert_eq!(
        db.query_row(
            "SELECT count(*) FROM workspace_tool_claims WHERE task='ws-late-tool-open-task'",
            [],
            |r| r.get::<_, i64>(0)
        )
        .unwrap(),
        0
    );
}

#[test]
fn late_initial_source_is_verified_and_delivered_before_report() {
    use sha2::{Digest, Sha256};
    use std::{
        io::Write,
        process::Command,
        time::{Duration, Instant},
    };
    let mut w = Workspace::new();
    w.stop();
    let projects = w.directory.path().join("provider/projects/fixture");
    std::fs::create_dir_all(&projects).unwrap();
    let transcript = projects.join("fixture-worker-b.jsonl");
    let text = "Original request: the icon toggles like a switch.";
    let command = "open work then wait for the worker";
    let human = json!({"uuid":"original","parentUuid":null,"sessionId":"fixture-worker-b","timestamp":"2026-12-10T00:00:00Z","type":"user","isSidechain":false,"promptSource":"typed","origin":{"kind":"human"},"message":{"role":"user","content":text}});
    std::fs::write(&transcript, format!("{human}\n")).unwrap();
    w.start();
    w.apply("late-worker", "commander", json!({"operation":"register","session":"worker-d","engine":"claude","provider_session":"fixture-worker-d","label":"worker-d"}));
    assert!(
        Command::new(env!("CARGO_BIN_EXE_ac"))
            .args(["workspace", "key"])
            .arg(&w.store)
            .arg("worker-d")
            .output()
            .unwrap()
            .status
            .success()
    );
    start(&w);
    w.apply("late-bind", "worker-b", binding(1, "worker-b"));
    w.apply("late-grant", "commander", json!({"operation":"grant","session":"worker-d","scope":{"kind":"company"},"capabilities":["work"],"source":w.show()["comments"][0]["source"],"reason":"Fixture work authority"}));
    let main_key = std::fs::read_to_string(w.credential("worker-b")).unwrap();
    let worker_key = std::fs::read_to_string(w.credential("worker-d")).unwrap();
    let http: ureq::Agent = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .build()
        .into();
    let mut response = http.post(format!("{}/api/tool-observations",w.endpoint)).header("authorization",format!("Bearer {}",main_key.trim())).send_json(json!({"session":"fixture-worker-b","tool":"late-tool","transcript":transcript,"command_digest":Sha256::digest(command.as_bytes()).iter().map(|b|format!("{b:02x}")).collect::<String>()})).unwrap();
    let receipt: Value = response.body_mut().read_json().unwrap();
    let token = receipt["token"].as_str().unwrap();
    let task = "ws-late-source-task";
    let open = json!({"operation":"open","title":"Task","body":"Details","requirements":"Do it","consumer":"worker-b","session":"worker-d"});
    assert!(
        w.command("late-source", "worker-b", open)
            .env("AC_WORK_SOURCE_RECEIPT", token)
            .output()
            .unwrap()
            .status
            .success()
    );
    let basis = thread(&w, task)["basis"]["task"]["expected"].clone();
    let sortie = w.apply(
        "late-take",
        "worker-d",
        json!({"operation":"take","task":task,"expected":basis}),
    )["result"]["key"]
        .clone();
    let mut timed = http
        .post(format!("{}/api/task-sources/{task}/timeout", w.endpoint))
        .header("authorization", format!("Bearer {}", worker_key.trim()))
        .send_json(json!({}))
        .unwrap();
    assert!(timed.status().is_success());
    let notice: Value = timed.body_mut().read_json().unwrap();
    assert_eq!(notice["state"], "pending");
    assert_eq!(notice["followups"][0]["state"], "unknown");
    let report = || json!({"operation":"report","task":task,"sortie":sortie,"expected":thread(&w,task)["basis"]["task"]["expected"],"summary":"Done","evidence":[{"reference":"test","observation":"Verified"}]});
    w.reject("late-before-input", "worker-d", report());
    let tool = json!({"uuid":"tool-row","parentUuid":"original","sessionId":"fixture-worker-b","timestamp":"2026-12-10T00:00:01Z","type":"assistant","isSidechain":false,"message":{"role":"assistant","content":[{"type":"tool_use","id":"late-tool","name":"Bash","input":{"command":command}}]}});
    writeln!(
        std::fs::OpenOptions::new()
            .append(true)
            .open(&transcript)
            .unwrap(),
        "{tool}"
    )
    .unwrap();
    let read = || -> Value {
        let mut response = http
            .get(format!("{}/api/task-sources/{task}?offset=0", w.endpoint))
            .header("authorization", format!("Bearer {}", main_key.trim()))
            .call()
            .unwrap();
        response.body_mut().read_json().unwrap()
    };
    let started = Instant::now();
    loop {
        let value = read();
        if value["followups"].as_array().is_some_and(|items| {
            items
                .iter()
                .any(|f| f["state"] == "ready" && f["recipient"] == "worker-d")
        }) {
            break;
        }
        assert!(
            started.elapsed() < Duration::from_secs(20),
            "late source did not become ready: {value}"
        );
        std::thread::sleep(Duration::from_millis(100));
    }
    let db = Connection::open(w.store.join("journal.sqlite3")).unwrap();
    let (prior, later): (String,String) = db.query_row("SELECT prior_tool,later_tool FROM workspace_terminal_followups WHERE task=?1 AND state='ready'",[task],|r|Ok((r.get(0)?,r.get(1)?))).unwrap();
    assert_eq!(
        prior, later,
        "this is the late initial path, not a descendant"
    );
    drop(db);
    w.reject("late-before-handoff", "worker-d", report());
    let mut received = false;
    for _ in 0..3 {
        let mut response = http
            .post(format!("{}/api/hook-claims", w.endpoint))
            .header("authorization", format!("Bearer {}", worker_key.trim()))
            .send_json(json!({"session":"fixture-worker-d"}))
            .unwrap();
        let value: Value = response.body_mut().read_json().unwrap();
        if value["text"].as_str().is_some_and(|s| s.contains(text)) {
            received = true;
            break;
        }
    }
    assert!(received, "worker must receive the original pinned input");
    w.apply("late-after-handoff", "worker-d", report());
}
