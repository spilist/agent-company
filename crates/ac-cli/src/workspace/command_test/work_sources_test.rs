use super::*;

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
    let mission = create_mission(&w, &main);
    let mut request = work(&w, &main, &mission);
    request["session"] = json!("worker-b");
    let task = w.apply("work", "worker-a", request)["result"]["object"]
        .as_str()
        .unwrap()
        .to_owned();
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
    let mission = create_mission(&w, &main);
    let mut request = work(&w, &main, &mission);
    request["session"] = json!("worker-b");
    let task = w.apply("work", "worker-a", request)["result"]["object"]
        .as_str()
        .unwrap()
        .to_owned();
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
    assert!(
        claim["text"]
            .as_str()
            .unwrap()
            .contains("Corrected request")
    );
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
    let mission = create_mission(&w, &main);
    let mut request = work(&w, &main, &mission);
    request["session"] = json!("worker-b");
    let task = w.apply("work", "worker-a", request)["result"]["object"]
        .as_str()
        .unwrap()
        .to_owned();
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
    assert!(
        claim["text"]
            .as_str()
            .unwrap()
            .contains("A correction before the report")
    );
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
