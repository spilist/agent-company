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
        !pending(&w.show(), "worker-b"),
        "a former assignee stops receiving the source"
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
    assert!(
        !pending(&w.show(), "worker-b"),
        "unverifiable historical coverage must not route corrections"
    );
}
