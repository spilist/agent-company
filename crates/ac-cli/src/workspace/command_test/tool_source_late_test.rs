use super::*;

#[test]
fn late_initial_source_is_verified_and_delivered_before_report() {
    late_initial_source(false, false);
}

#[test]
fn late_initial_source_selects_nearest_beyond_first_full_page() {
    late_initial_source(false, true);
}

pub(super) fn late_initial_source(image: bool, history: bool) {
    use std::time::{Duration, Instant};
    let (mut w, transcript) = fixture::transcript_fixture();
    let text = "Original request: the icon toggles like a switch.";
    let command = "open work then wait for the worker";
    let attachment = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+/a3sAAAAASUVORK5CYII=";
    let content = if image {
        json!([{"type":"text","text":text},{"type":"image","source":{"type":"base64","media_type":"image/png","data":attachment}}])
    } else {
        json!(text)
    };
    let mut entries = Vec::new();
    let mut parent = None::<String>;
    if history {
        for index in 0..55 {
            let id = format!("older-{index}");
            entries.push(json!({"uuid":id,"parentUuid":parent,"sessionId":"fixture-worker-b","timestamp":"2026-12-10T00:00:00Z","type":"user","isSidechain":false,"promptSource":"typed","origin":{"kind":"human"},"message":{"role":"user","content":format!("Older unrelated input {index}")}}));
            parent = Some(id);
        }
    }
    let human = json!({"uuid":"original","parentUuid":parent,"sessionId":"fixture-worker-b","timestamp":"2026-12-10T00:00:00Z","type":"user","isSidechain":false,"promptSource":"typed","origin":{"kind":"human"},"message":{"role":"user","content":content}});
    entries.push(human);
    std::fs::write(
        &transcript,
        entries
            .iter()
            .map(|entry| format!("{entry}\n"))
            .collect::<String>(),
    )
    .unwrap();
    w.start();
    fixture::enroll(&w, "late-worker", "worker-d", "claude");
    fixture::bind_main(&w, "late-bind");
    w.apply("late-grant", "commander", json!({"operation":"grant","session":"worker-d","scope":{"kind":"company"},"capabilities":["work"],"source":w.show()["comments"][0]["source"],"reason":"Fixture work authority"}));
    let main_key = std::fs::read_to_string(w.credential("worker-b")).unwrap();
    let recipient = if history { "worker-b" } else { "worker-d" };
    let provider = if history {
        "fixture-worker-b"
    } else {
        "fixture-worker-d"
    };
    let worker_key = std::fs::read_to_string(w.credential(recipient)).unwrap();
    let http = fixture::http();
    let receipt = fixture::observe(&w, &http, &main_key, "late-tool", &transcript, command);
    let token = receipt["token"].as_str().unwrap();
    let task = "ws-late-source-task";
    let open = json!({"operation":"open","title":"Task","body":"Details","requirements":"Do it","consumer":"worker-b","session":recipient});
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
        recipient,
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
    w.reject("late-before-input", recipient, report());
    let tool = json!({"uuid":"tool-row","parentUuid":"original","sessionId":"fixture-worker-b","timestamp":"2026-12-10T00:00:01Z","type":"assistant","isSidechain":false,"message":{"role":"assistant","content":[{"type":"tool_use","id":"late-tool","name":"Bash","input":{"command":command}}]}});
    fixture::append_tool(&transcript, &tool);
    let read = || fixture::read_sources(&w, &http, &main_key, task);
    let started = Instant::now();
    loop {
        let value = read();
        if value["followups"].as_array().is_some_and(|items| {
            items.iter().any(|f| {
                f["recipient"] == recipient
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
    w.reject("late-before-handoff", recipient, report());
    let received = fixture::claim_text(&w, &http, &worker_key, provider, |body| {
        if history {
            assert!(
                !body.contains("Older unrelated input"),
                "handoff must select only the nearest input"
            );
        }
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
        w.reject("late-after-handoff-unacked", recipient, report());
        let state = read();
        let item = state["followups"]
            .as_array()
            .unwrap()
            .iter()
            .find(|f| f["state"] == "ready" && f["recipient"] == recipient)
            .unwrap();
        let detail = fixture::read_followup(&w, task, recipient, item);
        assert!(detail.to_string().contains(text));
        w.reject("late-after-reading-unacked", recipient, report());
        fixture::ack_followup(&w, task, recipient, &detail);
    }
    w.apply("late-after-handoff", recipient, report());
}
