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

fn inputs_db(state: &std::path::Path, rows: &[(&str, &str, i64)]) {
    let dir = state.join("agent-company");
    std::fs::create_dir_all(&dir).unwrap();
    let db = rusqlite::Connection::open(dir.join("codex-inputs.sqlite3")).unwrap();
    db.execute_batch("CREATE TABLE input_event (id INTEGER PRIMARY KEY, session TEXT NOT NULL, turn TEXT NOT NULL, text TEXT NOT NULL, checkout TEXT, at INTEGER);").unwrap();
    for (session, text, at) in rows {
        db.execute(
            "INSERT INTO input_event(session,turn,text,checkout,at) VALUES (?1,'t',?2,'/repo',?3)",
            rusqlite::params![session, text, at],
        )
        .unwrap();
    }
}

fn task_sources(w: &Workspace, state: &std::path::Path, task: &str) -> Value {
    super::super::success(
        std::process::Command::new(env!("CARGO_BIN_EXE_ac"))
            .env("XDG_STATE_HOME", state)
            .args(["workspace", "task-sources"])
            .arg(&w.endpoint)
            .arg(w.credential("worker-b"))
            .arg(task)
            .output()
            .unwrap(),
    )
}

#[test]
fn verified_words_and_their_source_survive_a_terminal_that_cannot_be_resolved() {
    let w = Workspace::new();
    let request = "Conversation-first request with no main bound.";
    let thread = w.apply(
        "intent",
        "commander",
        json!({"operation":"discuss","target":{"kind":"main"},"body":request,"session":null}),
    )["result"]["thread"]
        .as_str()
        .unwrap()
        .to_owned();
    let mission = w.apply("goal", "commander", interpret(&w, &thread))["result"]["object"]
        .as_str()
        .unwrap()
        .to_owned();
    let unrouted =
        w.apply("unrouted", "commander", work(&w, &thread, &mission))["result"]["object"]
            .as_str()
            .unwrap()
            .to_owned();
    let mut routed = work(&w, &thread, &mission);
    routed["session"] = json!("worker-b");
    let routed = w.apply("routed", "commander", routed)["result"]["object"]
        .as_str()
        .unwrap()
        .to_owned();
    // The worker now holding the task has its own captured prompt; it is not the opener's.
    let state = tempfile::tempdir().unwrap();
    inputs_db(
        state.path(),
        &[("fixture-worker-b", "the worker's own prompt", 1)],
    );
    for task in [&unrouted, &routed] {
        let v = task_sources(&w, state.path(), task);
        assert_eq!(v["origin"]["words"], "verified", "{task}");
        assert_eq!(v["work_source"]["state"], "verified");
        assert_eq!(v["work_source"]["task"], *task);
        assert_eq!(v["work_source"]["thread"], thread);
        assert_eq!(
            v["work_source"]["messages"][0]["content"][0]["text"],
            request
        );
        assert_eq!(v["session"], "commander");
        assert!(v["provider_session"].is_null());
        assert_eq!(v["nearest_captured_input"]["state"], "unknown");
        assert_eq!(v["nearest_captured_input"]["cause"], "opener_not_found");
        assert!(v["nearest_captured_input"].get("text").is_none());
        assert_eq!(v["origin"]["later"]["terminal"]["state"], "unknown");
        assert!(v.get("state").is_none() && v.get("cause").is_none());
    }
}

/// The member skill's Orient line that pages the opener's terminal input, with its placeholders.
fn skill_terminal_line() -> String {
    let skill = include_str!("../../../../../.agents/skills/member/SKILL.md");
    let line = skill
        .lines()
        .find(|l| l.contains(".origin.later.terminal.read"))
        .expect("the member skill pages the terminal with the read argument list");
    line.replacen("AC ", "\"$AC\" ", 1)
        .replace(" ENDPOINT KEY TASK ", " \"$ENDPOINT\" \"$KEY\" \"$TASK\" ")
        .replace("xargs -0 -r AC", "xargs -0 -r \"$AC\"")
}

#[test]
fn the_member_skill_line_pages_terminal_input_of_any_provider_id_whole() {
    let mut w = Workspace::empty();
    w.start();
    // Registration asks only for a nonblank provider ID; main's must also name a hook marker, so
    // the opener here is the other enrolled session.
    let provider = "-x 'a b $HOME;\"\nz";
    for (id, native) in [("worker-a", "fixture-worker-a"), ("worker-b", provider)] {
        w.apply(id,"commander",json!({"operation":"register","session":id,"engine":"codex","provider_session":native,"label":id}));
        assert!(
            std::process::Command::new(env!("CARGO_BIN_EXE_ac"))
                .args(["workspace", "key"])
                .arg(&w.store)
                .arg(id)
                .output()
                .unwrap()
                .status
                .success()
        );
    }
    let main = start(&w);
    w.apply("grant-b","commander",json!({"operation":"grant","session":"worker-b","scope":{"kind":"company"},"capabilities":["create","work"],"source":w.show()["comments"][0]["source"],"reason":"Fixture opener"}));
    let task = w.apply("opened","worker-b",json!({"operation":"open","title":"Odd provider","body":"Opened from a session whose provider ID needs quoting.","requirements":"Page its terminal.","session":null,"consumer":"worker-a"}))["result"]["object"].as_str().unwrap().to_owned();
    assert!(!main.is_empty());
    let state = tempfile::tempdir().unwrap();
    inputs_db(
        state.path(),
        &[
            (provider, "before the task", 1),
            (provider, "after the task", 4_102_444_800),
            ("-x", "a split argument", 4_102_444_800),
        ],
    );
    let v = task_sources(&w, state.path(), &task);
    let terminal = &v["origin"]["later"]["terminal"];
    assert_eq!(terminal["captured_after_open"], 1);
    assert_eq!(
        terminal["read"],
        json!(["conversations", "inputs", provider, "1"])
    );
    let line = skill_terminal_line();
    let out = std::process::Command::new("sh")
        .arg("-c")
        .arg(&line)
        .env("XDG_STATE_HOME", state.path())
        .env("AC", env!("CARGO_BIN_EXE_ac"))
        .env("ENDPOINT", &w.endpoint)
        .env("KEY", w.credential("worker-b"))
        .env("TASK", &task)
        .output()
        .unwrap();
    let page = super::super::success(out);
    assert_eq!(page["session"], provider, "{line}");
    let excerpts: Vec<&str> = page["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["excerpt"].as_str().unwrap())
        .collect();
    assert_eq!(excerpts, ["after the task"]);
}
