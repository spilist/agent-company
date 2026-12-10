use super::*;

#[path = "tool_source_helpers.rs"]
mod tool_source_helpers;
#[path = "tool_source_image_test.rs"]
mod tool_source_image_test;
use tool_source_helpers as fixture;

#[test]
fn retired_inactive_session_reclaims_full_tool_history_without_reopening_it() {
    let w = Workspace::new();
    start(&w);
    w.apply("bind-b", "worker-b", binding(1, "worker-b"));
    let db = Connection::open(w.store.join("journal.sqlite3")).unwrap();
    db.execute_batch("WITH RECURSIVE n(i) AS (VALUES(1) UNION ALL SELECT i+1 FROM n WHERE i<262144) INSERT INTO workspace_tool_closed SELECT 'worker-a','fixture-worker-a','closed-'||i FROM n; WITH RECURSIVE n(i) AS (VALUES(1) UNION ALL SELECT i+1 FROM n WHERE i<4096) INSERT INTO workspace_tool_receipts SELECT 'token-'||i,'worker-a','fixture-worker-a','uncompacted-'||i,'/tmp/log','digest',unixepoch('now')+120,1 FROM n;").unwrap();
    drop(db);
    let key = std::fs::read_to_string(w.credential("worker-b")).unwrap();
    let http: ureq::Agent = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .build()
        .into();
    let observe = || {
        http.post(format!("{}/api/tool-observations",w.endpoint)).header("authorization",format!("Bearer {}",key.trim())).send_json(json!({"session":"fixture-worker-b","tool":"fresh-tool","transcript":"/tmp/log","command_digest":"a".repeat(64)})).unwrap()
    };
    assert!(
        !observe().status().is_success(),
        "closed-history saturation must fail closed"
    );
    let retire = |actor: &str| {
        std::process::Command::new(env!("CARGO_BIN_EXE_ac"))
            .args(["workspace", "retire-tool-session"])
            .arg(&w.endpoint)
            .arg(w.credential(actor))
            .arg("fixture-worker-a")
            .output()
            .unwrap()
    };
    assert!(!retire("worker-b").status.success());
    let first = crate::success(retire("commander"));
    assert_eq!(first["compacted_tombstones"], 262144);
    assert_eq!(
        crate::success(retire("commander")),
        first,
        "retirement replay must be stable"
    );
    assert!(
        observe().status().is_success(),
        "fresh session can resume capturing"
    );
    w.reject("bind-retired", "worker-a", binding(2, "worker-a"));
}

#[test]
fn hook_receipt_binds_compound_tool_opens_once_and_closes() {
    use crate::success;
    use sha2::{Digest, Sha256};
    use std::io::Write;
    use std::process::Command;
    let (mut w, transcript) = fixture::transcript_fixture();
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
    fixture::enroll(&w, "stranger", "worker-c", "codex");
    fixture::enroll(&w, "followup-worker", "worker-d", "claude");
    fixture::bind_main(&w, "bind-b");
    let key = std::fs::read_to_string(w.credential("worker-b")).unwrap();
    let http = fixture::http();
    let result = fixture::observe(&w, &http, &key, "tool-one", &transcript, command);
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
    let correction = "Sensitive later input about a different task.";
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
    let report = |sortie: &Value| json!({"operation":"report","task":task,"sortie":sortie,"expected":thread(&w,task)["basis"]["task"]["expected"],"summary":"Visible work complete; later input relevance remains unknown.","evidence":[{"reference":"test","observation":"Verified"}]});
    w.reject("before-followup", "worker-d", report(&sortie));
    let started = std::time::Instant::now();
    loop {
        let source = read(task);
        if source["followups"]
            .as_array()
            .unwrap()
            .iter()
            .any(|f| f["state"] == "unknown" && f["recipient"] == "worker-d")
        {
            break;
        }
        assert!(
            started.elapsed() < std::time::Duration::from_secs(20),
            "follow-up uncertainty did not become visible: {source}"
        );
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    let worker_a_key = std::fs::read_to_string(w.credential("worker-a")).unwrap();
    loop {
        let mut worker_a = http
            .get(format!(
                "{}/api/task-sources/ws-tool-open-task?offset=0",
                w.endpoint
            ))
            .header("authorization", format!("Bearer {}", worker_a_key.trim()))
            .call()
            .unwrap();
        let page: Value = worker_a.body_mut().read_json().unwrap();
        assert!(!page.to_string().contains(correction));
        if page["followups"]
            .as_array()
            .unwrap()
            .iter()
            .any(|f| f["state"] == "unknown")
        {
            break;
        }
        assert!(
            started.elapsed() < std::time::Duration::from_secs(20),
            "second task uncertainty not visible: {page}"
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
    let notified = fixture::claim_text(&w, &http, &worker_key, "fixture-worker-d", |text| {
        assert!(
            !text.contains(correction),
            "unlinked sensitive input must not reach the worker"
        );
        text.contains("unknown")
    });
    assert!(notified, "worker must receive the unknown-status notice");
    w.reject("after-followup-handoff", "worker-d", report(&resumed));
    let state = read(task);
    let item = state["followups"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["state"] == "unknown" && f["recipient"] == "worker-d")
        .unwrap();
    let detail = fixture::read_followup(&w, task, "worker-d", item);
    assert_eq!(detail["state"], "unknown");
    assert!(!detail.to_string().contains(correction));
    w.reject("after-followup-read", "worker-d", report(&resumed));
    fixture::ack_followup(&w, task, "worker-d", &detail);
    w.apply("after-followup", "worker-d", report(&resumed));
    let after = w
        .command("late-tool-open", "worker-b", open)
        .env("AC_WORK_SOURCE_RECEIPT", token)
        .output()
        .unwrap();
    let after = crate::success(after);
    assert_eq!(after["source_context"]["state"], "unknown");
    assert!(
        after["source_context"]["reason"]
            .as_str()
            .unwrap()
            .contains("expired, closed or did not match")
    );
    let unknown = read("ws-late-tool-open-task");
    assert_eq!(unknown["state"], "unknown");
    assert!(
        unknown["reason"]
            .as_str()
            .unwrap()
            .contains("expired, closed or did not match")
    );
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
    late_initial_source(false);
}

fn late_initial_source(image: bool) {
    use std::{
        io::Write,
        time::{Duration, Instant},
    };
    let (mut w, transcript) = fixture::transcript_fixture();
    let text = "Original request: the icon toggles like a switch.";
    let command = "open work then wait for the worker";
    let attachment = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+/a3sAAAAASUVORK5CYII=";
    let content = if image {
        json!([{"type":"text","text":text},{"type":"image","source":{"type":"base64","media_type":"image/png","data":attachment}}])
    } else {
        json!(text)
    };
    let human = json!({"uuid":"original","parentUuid":null,"sessionId":"fixture-worker-b","timestamp":"2026-12-10T00:00:00Z","type":"user","isSidechain":false,"promptSource":"typed","origin":{"kind":"human"},"message":{"role":"user","content":content}});
    std::fs::write(&transcript, format!("{human}\n")).unwrap();
    w.start();
    fixture::enroll(&w, "late-worker", "worker-d", "claude");
    fixture::bind_main(&w, "late-bind");
    w.apply("late-grant", "commander", json!({"operation":"grant","session":"worker-d","scope":{"kind":"company"},"capabilities":["work"],"source":w.show()["comments"][0]["source"],"reason":"Fixture work authority"}));
    let main_key = std::fs::read_to_string(w.credential("worker-b")).unwrap();
    let worker_key = std::fs::read_to_string(w.credential("worker-d")).unwrap();
    let http = fixture::http();
    let receipt = fixture::observe(&w, &http, &main_key, "late-tool", &transcript, command);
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
            items.iter().any(|f| {
                f["recipient"] == "worker-d"
                    && if image {
                        f["state"] == "unknown"
                            && f["reason"]
                                .as_str()
                                .is_some_and(|reason| reason.contains("attachments"))
                    } else {
                        f["state"] == "ready"
                    }
            })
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
    let (prior, later): (String,String) = db.query_row("SELECT prior_tool,later_tool FROM workspace_terminal_followups WHERE task=?1 AND state=?2",rusqlite::params![task,if image {"unknown"} else {"ready"}],|r|Ok((r.get(0)?,r.get(1)?))).unwrap();
    assert_eq!(
        prior, later,
        "this is the late initial path, not a descendant"
    );
    drop(db);
    w.reject("late-before-handoff", "worker-d", report());
    let received = fixture::claim_text(&w, &http, &worker_key, "fixture-worker-d", |body| {
        if image {
            body.contains("task-sources") && body.contains("task-followup")
        } else {
            body.contains(text)
        }
    });
    assert!(received, "worker must receive the original pinned input");
    if image {
        tool_source_image_test::inspect_and_ack(&w, &http, &worker_key, task, attachment, report());
    } else {
        w.reject("late-after-handoff-unacked", "worker-d", report());
        let state = read();
        let item = state["followups"]
            .as_array()
            .unwrap()
            .iter()
            .find(|f| f["state"] == "ready" && f["recipient"] == "worker-d")
            .unwrap();
        let detail = fixture::read_followup(&w, task, "worker-d", item);
        assert!(detail.to_string().contains(text));
        w.reject("late-after-reading-unacked", "worker-d", report());
        fixture::ack_followup(&w, task, "worker-d", &detail);
    }
    w.apply("late-after-handoff", "worker-d", report());
}
