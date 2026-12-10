use super::*;

#[test]
fn hook_receipt_binds_compound_tool_opens_once_and_closes() {
    use crate::success;
    use sha2::{Digest, Sha256};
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
    let open = json!({"operation":"open","title":"Task","body":"Details","requirements":"Do it","consumer":"worker-b","session":"worker-b"});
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
    assert!(
        http.post(format!("{}/api/tool-observations/close", w.endpoint))
            .header("authorization", format!("Bearer {}", key.trim()))
            .send_json(json!({"session":"fixture-worker-b","tool":"tool-one"}))
            .unwrap()
            .status()
            .is_success()
    );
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
    let second = wait("ws-tool-open-two-task");
    assert_eq!(second["state"], "ready", "{second}");
    assert_eq!(first["head"], second["head"]);
    assert_eq!(second["messages"][0]["content"][0]["text"], prompt);
    let other = std::fs::read_to_string(w.credential("worker-a")).unwrap();
    let denied = http
        .get(format!(
            "{}/api/task-sources/ws-tool-open-task?offset=0",
            w.endpoint
        ))
        .header("authorization", format!("Bearer {}", other.trim()))
        .call()
        .unwrap();
    assert!(!denied.status().is_success());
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

fn assigned_work(w: &Workspace, main: &str) -> String {
    let mission = create_mission(w, main);
    let mut request = work(w, main, &mission);
    request["session"] = json!("worker-b");
    w.apply("work", "worker-a", request)["result"]["object"]
        .as_str()
        .unwrap()
        .to_owned()
}

fn claim_text(w: &Workspace) -> String {
    let key = std::fs::read_to_string(w.credential("worker-b")).unwrap();
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .build()
        .into();
    let claim: Value = agent
        .post(format!("{}/api/hook-claims", w.endpoint))
        .header("authorization", format!("Bearer {}", key.trim()))
        .send_json(json!({"session":"fixture-worker-b"}))
        .unwrap()
        .body_mut()
        .read_json()
        .unwrap();
    claim["text"].as_str().unwrap().to_owned()
}

#[test]
fn work_sources_reconstruct_exact_fenced_text_not_later_input() {
    let w = Workspace::new();
    let main = start(&w);
    w.apply("first-amend", "commander", json!({"operation":"amend","thread":main,"comment":"intent","body":"The icon should toggle like a dashboard."}));
    let (_, task) = create_work(&w, &main);
    std::thread::sleep(std::time::Duration::from_millis(5));
    w.apply(
        "later-amend",
        "commander",
        json!({"operation":"amend","thread":main,"comment":"intent","body":"Later correction."}),
    );
    w.apply(
        "later-post",
        "commander",
        json!({"operation":"comment","thread":main,"body":"Later additional input."}),
    );
    let view = w.show();
    let source = view["work_sources"]
        .as_array()
        .unwrap()
        .iter()
        .find(|source| source["task"] == task)
        .unwrap();
    assert_eq!(source["state"], "verified");
    assert_eq!(source["messages"].as_array().unwrap().len(), 1);
    assert_eq!(
        source["messages"][0]["content"][0]["text"],
        "The icon should toggle like a dashboard."
    );
}

#[test]
fn amended_commander_image_is_unknown_in_historical_work_sources() {
    let w = Workspace::new();
    let main = start(&w);
    let image = upload_image(&w);
    w.apply(
        "picture",
        "commander",
        json!({"operation":"comment","thread":main,"body":"First wording", "images":[image["id"]]}),
    );
    w.apply(
        "picture-amend",
        "commander",
        json!({"operation":"amend","thread":main,"comment":"picture","body":"Corrected wording"}),
    );
    let (_, task) = create_work(&w, &main);
    let view = w.show();
    let source = view["work_sources"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["task"] == task)
        .unwrap();
    assert_eq!(source["state"], "unknown");
    assert!(source.get("messages").is_none());
    let picture = view["comments"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == "picture")
        .unwrap();
    assert_eq!(picture["images"][0]["id"], image["id"]);
}

#[test]
fn assigned_worker_receives_the_fenced_source() {
    let w = Workspace::new();
    let main = start(&w);
    let task = assigned_work(&w, &main);
    let view = super::super::success(
        std::process::Command::new(env!("CARGO_BIN_EXE_ac"))
            .args(["workspace", "show"])
            .arg(&w.endpoint)
            .arg(w.credential("worker-b"))
            .output()
            .unwrap(),
    );
    let source = view["work_sources"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["task"] == task)
        .unwrap();
    assert_eq!(source["state"], "verified");
    assert_eq!(
        source["messages"][0]["content"][0]["text"],
        "Own this product's first-use journey, including the next eligible case. These two enrolled sessions may replace main within the same scope."
    );
}

#[test]
fn linked_corrections_follow_verified_basis_and_current_task_assignment() {
    let w = Workspace::new();
    let main = start(&w);
    let task = assigned_work(&w, &main);
    let pending = |view: &Value, who: &str| {
        view["delivery"]["pending"]
            .as_array()
            .unwrap()
            .iter()
            .any(|p| p["thread"] == main && p["session"] == who)
    };
    std::thread::sleep(std::time::Duration::from_millis(5));
    w.apply(
        "new-input",
        "commander",
        json!({"operation":"comment","thread":main,"body":"Later input outside the work basis"}),
    );
    assert!(
        !pending(&w.show(), "worker-b"),
        "later posts are not inferred to be relevant"
    );
    w.apply(
        "correct-source",
        "commander",
        json!({"operation":"amend","thread":main,"comment":"intent","body":"Corrected request"}),
    );
    assert!(pending(&w.show(), "worker-b"));
    let worker_view = super::super::success(
        std::process::Command::new(env!("CARGO_BIN_EXE_ac"))
            .args(["workspace", "show"])
            .arg(&w.endpoint)
            .arg(w.credential("worker-b"))
            .output()
            .unwrap(),
    );
    let linked = worker_view["work_sources"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["task"] == task)
        .unwrap();
    assert_eq!(
        linked["messages"][0]["content"][0]["text"],
        "Own this product's first-use journey, including the next eligible case. These two enrolled sessions may replace main within the same scope."
    );
    assert_eq!(
        linked["corrections"][0]["message"]["content"][0]["text"],
        "Corrected request"
    );
    let route = thread(&w, &task);
    w.apply("reroute", "worker-a", json!({"operation":"assign","thread":task,"session":"worker-a","generation":route["generation"],"expected":route["basis"]["task"]["expected"],"reason":"Test reassignment"}));
    assert!(
        pending(&w.show(), "worker-b"),
        "a former assignee keeps its committed correction"
    );
    let former = super::super::success(
        std::process::Command::new(env!("CARGO_BIN_EXE_ac"))
            .args(["workspace", "show"])
            .arg(&w.endpoint)
            .arg(w.credential("worker-b"))
            .output()
            .unwrap(),
    );
    assert!(
        former["work_sources"]
            .as_array()
            .unwrap()
            .iter()
            .any(|s| s["task"] == task
                && s["corrections"][0]["message"]["content"][0]["text"] == "Corrected request"),
        "former recipient can still inspect an oversized correction and its attachments"
    );
    let route = thread(&w, &task);
    w.apply("restore-route", "worker-a", json!({"operation":"assign","thread":task,"session":"worker-b","generation":route["generation"],"expected":route["basis"]["task"]["expected"],"reason":"Test assignment"}));
    assert!(pending(&w.show(), "worker-b"));
    let claim = claim_text(&w);
    assert!(claim.contains("Corrected request"));
    assert!(
        !pending(&w.show(), "worker-b"),
        "the claimed version is held"
    );
    w.apply(
        "second-correction",
        "commander",
        json!({"operation":"amend","thread":main,"comment":"intent","body":"A second correction"}),
    );
    assert!(
        pending(&w.show(), "worker-b"),
        "an edit after the claim is pending again"
    );
    let db = Connection::open(w.store.join("journal.sqlite3")).unwrap();
    db.execute("UPDATE workspace_interpretations SET document=json_set(document,'$.basis.coverage.digest','damaged') WHERE id='work'", []).unwrap();
    let corrupt = w.show();
    assert!(
        !pending(&corrupt, "worker-b"),
        "an unverifiable source is not delivered"
    );
    let source = corrupt["work_sources"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["task"] == task)
        .unwrap();
    assert!(
        source["pending_corrections"]
            .as_array()
            .unwrap()
            .iter()
            .any(|p| p["session"] == "worker-b"),
        "the previously verified obligation remains visible"
    );
}

#[test]
fn a_report_cannot_overtake_a_linked_correction() {
    let w = Workspace::new();
    let main = start(&w);
    w.apply("work-grant", "commander", json!({"operation":"grant","session":"worker-b","scope":{"kind":"company"},"capabilities":["work","manage"],"source":w.show()["comments"][0]["source"],"reason":"Fixture work grant"}));
    let task = assigned_work(&w, &main);
    let basis = thread(&w, &task)["basis"]["task"]["expected"].clone();
    let sortie = w.apply(
        "pickup",
        "worker-b",
        json!({"operation":"take","task":task,"expected":basis}),
    )["result"]["key"]
        .clone();
    std::thread::sleep(std::time::Duration::from_millis(5));
    w.apply("fix", "commander", json!({"operation":"amend","thread":main,"comment":"intent","body":"A correction before the report"}));
    let report = || json!({"operation":"report","task":task,"sortie":sortie,"expected":thread(&w,&task)["basis"]["task"]["expected"],"summary":"Done", "evidence":[{"reference":"test","observation":"Verified"}]});
    w.reject("early-report", "worker-b", report());
    let view = w.show();
    let source = view["work_sources"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["task"] == task)
        .unwrap();
    assert_eq!(source["pending_corrections"][0]["session"], "worker-b");
    let db = Connection::open(w.store.join("journal.sqlite3")).unwrap();
    let amendment: i64 = db
        .query_row(
            "SELECT sequence FROM workspace_amendments WHERE id='fix'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    let digest: String = db
        .query_row(
            "SELECT digest FROM workspace_amendments WHERE id='fix'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    let delivery = json!({"id":"reserved-test","session":"worker-b","provider_session":"fixture-worker-b","thread":main,"generation":1,"messages":[{"id":"intent","digest":digest}]}).to_string();
    db.execute("INSERT INTO workspace_deliveries(id,thread,session,generation,document,sent_at) VALUES ('reserved-test',?1,'worker-b',1,?2,'2026-01-01T00:00:00Z')", [&main,&delivery]).unwrap();
    db.execute("INSERT INTO workspace_acknowledgements(session,comment,recorded_at,amendment) VALUES ('worker-b','intent','2026-01-01T00:00:00Z',?1)", [amendment]).unwrap();
    w.reject("unconfirmed-report", "worker-b", report());
    db.execute(
        "DELETE FROM workspace_deliveries WHERE id='reserved-test'",
        [],
    )
    .unwrap();
    db.execute(
        "DELETE FROM workspace_acknowledgements WHERE session='worker-b' AND comment='intent'",
        [],
    )
    .unwrap();
    drop(db);
    let claim = claim_text(&w);
    assert!(claim.contains("A correction before the report"));
    let db = Connection::open(w.store.join("journal.sqlite3")).unwrap();
    let saved: String = db
        .query_row(
            "SELECT source FROM workspace_amendments WHERE id='fix'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    db.execute(
        "UPDATE workspace_amendments SET source='{}' WHERE id='fix'",
        [],
    )
    .unwrap();
    w.reject("corrupt-source-report", "worker-b", report());
    db.execute(
        "UPDATE workspace_amendments SET source=?1 WHERE id='fix'",
        [saved],
    )
    .unwrap();
    db.execute(
        "UPDATE workspace_amendments SET body='damaged body' WHERE id='fix'",
        [],
    )
    .unwrap();
    w.reject("corrupt-body-report", "worker-b", report());
    db.execute(
        "UPDATE workspace_amendments SET body='A correction before the report' WHERE id='fix'",
        [],
    )
    .unwrap();
    let saved_digest: String = db
        .query_row(
            "SELECT digest FROM workspace_amendments WHERE id='fix'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    db.execute("UPDATE workspace_amendments SET digest=(SELECT digest FROM workspace_comments WHERE id='intent') WHERE id='fix'",[]).unwrap();
    w.reject("corrupt-equal-digest-report", "worker-b", report());
    db.execute(
        "UPDATE workspace_amendments SET digest=?1 WHERE id='fix'",
        [saved_digest],
    )
    .unwrap();
    drop(db);
    w.apply("valid-report", "worker-b", report());
    let route = thread(&w, &task);
    w.apply("return", "worker-b", json!({"operation":"return_thread","thread":task,"session":"worker-b","generation":route["generation"]}));
    w.apply("after-report", "commander", json!({"operation":"amend","thread":main,"comment":"intent","body":"Correction after report and return"}));
    let view = w.show();
    let source = view["work_sources"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["task"] == task)
        .unwrap();
    assert!(
        source["pending_corrections"]
            .as_array()
            .unwrap()
            .iter()
            .any(|p| p["session"] == "worker-a"),
        "a later correction is exposed on reported work after return"
    );
}
