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

fn origin(w: &Workspace, task: &str) -> Value {
    let state = tempfile::tempdir().unwrap();
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_ac"))
        .env("XDG_STATE_HOME", state.path())
        .args(["workspace", "task-sources"])
        .arg(&w.endpoint)
        .arg(w.credential("worker-b"))
        .arg(task)
        .output()
        .unwrap();
    super::super::success(out)["origin"].clone()
}

fn keyed_work(w: &Workspace, thread: &str, key: &str) -> String {
    let mission =
        w.apply(&format!("{key}-goal"), "worker-a", interpret(w, thread))["result"]["object"]
            .as_str()
            .unwrap()
            .to_owned();
    w.apply(
        &format!("{key}-work"),
        "worker-a",
        work(w, thread, &mission),
    )["result"]["object"]
        .as_str()
        .unwrap()
        .to_owned()
}

fn ids(v: &Value) -> Vec<&str> {
    v.as_array()
        .unwrap()
        .iter()
        .map(|x| x.as_str().unwrap())
        .collect()
}

#[test]
fn worker_origin_separates_verified_words_from_corrections_that_came_after() {
    let w = Workspace::new();
    let main = start(&w);
    w.apply(
        "second",
        "commander",
        json!({"operation":"comment","thread":main,"body":"Also keep the icon toggle."}),
    );
    w.apply(
        "relay",
        "worker-a",
        json!({"operation":"comment","thread":main,"body":"Main's citation of the request."}),
    );
    let (_, task) = create_work(&w, &main);
    std::thread::sleep(std::time::Duration::from_millis(5));
    w.apply(
        "after-amend",
        "commander",
        json!({"operation":"amend","thread":main,"comment":"second","body":"Keep the icon toggle, but only on phones."}),
    );
    w.apply(
        "after-post",
        "commander",
        json!({"operation":"comment","thread":main,"body":"Another topic."}),
    );
    let task_thread = w.show()["threads"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["target"]["id"] == task)
        .unwrap()["id"]
        .clone();
    w.apply(
        "task-correction",
        "commander",
        json!({"operation":"comment","thread":task_thread,"body":"Correction on the task itself."}),
    );
    let o = origin(&w, &task);
    assert_eq!(o["kind"], "work");
    assert_eq!(o["words"], "verified");
    assert_eq!(o["scope"]["commander_messages"], 2);
    assert_eq!(o["scope"]["other_messages"], 1);
    let source = &o["later"]["source_conversation"];
    assert_eq!(source["relevance"], "unknown");
    assert_eq!(ids(&source["commander_after_scope"]), ["after-post"]);
    assert_eq!(ids(&source["amended_after_creation"]), ["second"]);
    assert_eq!(
        ids(&o["later"]["task_threads"][0]["commander"]),
        ["task-correction"]
    );
    assert_eq!(o["later"]["terminal"]["state"], "unknown");
}

#[test]
fn worker_origin_tells_a_verified_scope_without_the_commander_from_an_unknown_one() {
    let w = Workspace::new();
    let main = start(&w);
    let relayed = w.apply("relayed", "worker-a", json!({"operation":"discuss","target":{"kind":"main"},"body":"Main relays a request it heard elsewhere.","session":null}))["result"]["thread"].as_str().unwrap().to_owned();
    let empty = keyed_work(&w, &relayed, "empty");
    let o = origin(&w, &empty);
    assert_eq!(o["kind"], "work");
    assert_eq!(o["words"], "none_in_scope");
    assert_eq!(o["scope"]["state"], "verified");
    assert_eq!(o["scope"]["commander_messages"], 0);
    assert!(o["scope"]["covered_messages"].as_u64().unwrap() >= 1);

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
    let unknown = keyed_work(&w, &main, "unknown");
    let o = origin(&w, &unknown);
    assert_eq!(o["words"], "unknown");
    assert_eq!(o["scope"]["state"], "unknown");
    assert!(o["scope"]["commander_messages"].is_null());

    let missing = origin(&w, "ws-no-such-task");
    assert_eq!(missing["kind"], "unknown");
    assert_eq!(missing["words"], "unknown");
}

#[test]
fn worker_origin_keeps_a_delegated_open_unknown_and_a_commander_open_verified() {
    let w = Workspace::new();
    w.open();
    let o = origin(&w, "ws-request-task");
    assert_eq!(o["kind"], "commander_open");
    assert_eq!(o["words"], "verified");
    assert_eq!(o["scope"]["opened_by"], "commander");

    let main = start(&w);
    let delegated = w.apply("delegated-task","worker-a",json!({"operation":"open","title":"Qualified improvement","body":"I will implement the preserved instruction.","requirements":"Preserve authority and exact input.","session":null,"consumer":"worker-a"}))["result"]["object"].as_str().unwrap().to_owned();
    let o = origin(&w, &delegated);
    assert_eq!(o["kind"], "delegated_open");
    assert_eq!(o["words"], "unknown");
    assert_eq!(o["requirements_by"], "worker-a");
    assert!(o["later"].get("source_conversation").is_none());
    let missing = o["missing"].as_array().unwrap();
    assert!(
        missing
            .iter()
            .any(|m| m.as_str().unwrap().contains("unknown, not zero"))
    );
    assert!(!main.is_empty());
    w.apply("second-conversation", "commander", json!({"operation":"discuss","target":{"kind":"task","id":delegated},"body":"A correction in a new conversation about this task.","session":null}));
    let o = origin(&w, &delegated);
    let threads = o["later"]["task_threads"].as_array().unwrap();
    assert_eq!(threads.len(), 2);
    assert_eq!(
        threads
            .iter()
            .map(|t| t["commander"].as_array().unwrap().len())
            .sum::<usize>(),
        1
    );
    assert_eq!(o["scope"]["state"], "unlinked");
}
