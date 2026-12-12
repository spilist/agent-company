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
fn task_sources_worker_reads_opener_last_captured_prompt_without_manual_original() {
    let w = Workspace::new();
    w.open();
    let state = tempfile::tempdir().unwrap();
    let agent_state = state.path().join("agent-company");
    std::fs::create_dir_all(&agent_state).unwrap();
    let db_path = agent_state.join("codex-inputs.sqlite3");
    let db = rusqlite::Connection::open(&db_path).unwrap();
    db.execute_batch("CREATE TABLE input_event (id INTEGER PRIMARY KEY, session TEXT NOT NULL, turn TEXT NOT NULL, text TEXT NOT NULL, checkout TEXT, at INTEGER);").unwrap();
    db.execute("INSERT INTO input_event(session,turn,text,checkout,at) VALUES ('fixture-worker-a','t','toggle icon stays put','/repo',1)", []).unwrap();
    drop(db);
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_ac"))
        .env("XDG_STATE_HOME", state.path())
        .args(["workspace", "task-sources"])
        .arg(&w.endpoint)
        .arg(w.credential("worker-b"))
        .arg("ws-request-task")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["provider_session"], "fixture-worker-a");
    assert_eq!(v["nearest_captured_input"]["state"], "ready");
    assert_eq!(v["nearest_captured_input"]["text"], "toggle icon stays put");
}

#[test]
fn task_sources_missing_input_db_is_unknown_with_cause_not_a_fence() {
    let w = Workspace::new();
    w.open();
    let state = tempfile::tempdir().unwrap();
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_ac"))
        .env("XDG_STATE_HOME", state.path())
        .args(["workspace", "task-sources"])
        .arg(&w.endpoint)
        .arg(w.credential("worker-b"))
        .arg("ws-request-task")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["nearest_captured_input"]["state"], "unknown");
    assert_eq!(v["nearest_captured_input"]["cause"], "read_error");
}

#[test]
fn the_same_image_retains_each_attaching_release_in_the_message_and_work_source() {
    let w = Workspace::new();
    let thread = start(&w);
    let image = upload_image(&w);
    let picture = |releases: Value| {
        json!({
            "operation":"comment", "thread":thread, "body":"", "images":[image["id"]],
            "image_releases":releases
        })
    };
    w.reject("missing-release", "commander", picture(json!([])));
    w.reject(
        "invalid-release",
        "commander",
        picture(json!(["not a revision"])),
    );
    let releases = ["a".repeat(40), "b".repeat(40)];
    for (i, release) in releases.iter().enumerate() {
        w.apply(
            &format!("picture-{i}"),
            "commander",
            picture(json!([release])),
        );
    }
    let (_, task) = create_work(&w, &thread);
    let view = w.show();
    let source = view["work_sources"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["task"] == task)
        .unwrap();
    for (i, release) in releases.iter().enumerate() {
        let id = format!("picture-{i}");
        let comment = view["comments"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["id"] == id)
            .unwrap();
        let event = source["messages"]
            .as_array()
            .unwrap()
            .iter()
            .find(|m| m["id"] == id)
            .unwrap();
        assert_eq!(event["content"][0], comment["images"][0]);
        assert_eq!(comment["images"][0]["id"], image["id"]);
        assert_eq!(comment["images"][0]["client_release"], *release);
    }
}
