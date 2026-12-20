use super::*;

// Replay the actual response from before a retake, independent of HTTP timing.
pub(super) fn refuse_stale_pass(w: &Workspace, reported: Value, reason: &str) {
    with_state(w, move || reported.clone(), |cmd| refused(cmd, reason));
}

pub(super) fn with_state(
    w: &Workspace,
    state: impl Fn() -> Value + Clone + Send + Sync + 'static,
    run: impl FnOnce(Command),
) {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .enable_all()
        .build()
        .unwrap();
    let listener = runtime
        .block_on(tokio::net::TcpListener::bind("127.0.0.1:0"))
        .unwrap();
    let endpoint = format!("http://{}/agent-company", listener.local_addr().unwrap());
    let app = axum::Router::new().route(
        "/agent-company/api/state",
        axum::routing::get(move || async move { axum::Json(state()) }),
    );
    runtime.spawn(async move { axum::serve(listener, app).await.unwrap() });
    let (store, key) = (w.store.to_str().unwrap(), w.credential(STARTER));
    run(worker(w, "", &["pass", store, &endpoint, key.to_str().unwrap(), "w5"]));
}

#[test]
fn an_advertised_prompt_channel_marks_only_that_delivery_and_records_seen() {
    let (w, stand, _) = super::super::begun(
        "opencode",
        vec![super::pane("%1", "opencode", super::super::OWN, "idle", json!({"delivery":"prompt"}))],
    );
    let first = stand.post(200, 0);
    assert_eq!(first["delivery"], true);
    assert_eq!(first["expect_idle"], true);
    assert_eq!(first["expect_session_id"], super::super::OWN);
    let id = first["id"].as_str().unwrap();
    stand.set(vec![super::pane(
        "%1",
        "opencode",
        super::super::OWN,
        "idle",
        json!({"delivery":"prompt","latest_request":format!("Agent Company delivery {id} first")}),
    )]);
    super::super::until("the prompt delivery seen", || super::super::seen(&w, 0).then_some(()));
}

#[test]
fn an_opencode_worker_is_started_followed_and_closed() {
    let (mut w, stand, root) = fixture();
    product(&w, &root, "opencode");
    let slot = |n: u8| format!("{}/slots/{n}", root.display());
    let home = slot(1);
    let tree = format!("{home}/tree");
    let files = format!("{tree}/.worker");
    let shell = |cwd: &str, more: Value| {
        let mut facts = json!({"session_id":null,"pid":77,"started":5,"cwd":cwd});
        for (key, value) in more.as_object().into_iter().flatten() {
            facts[key] = value.clone();
        }
        pane("%5", "shell", "thread-9", "running", facts)
    };
    stand.set(vec![shell(&tree, json!({}))]);
    refused(
        begin(&w, "no-opencode", "opencode", "%1"),
        "no slot was claimed",
    );
    assert!(
        !root.join("slots/1/tree").exists(),
        "preflight must precede slot claim"
    );
    stand.extensions(vec![
        json!({"id":"opencode","kind":"agent","builtin":true,"enabled":true,"missing_requires":[]}),
    ]);
    let started = begin(&w, "w5", "opencode:example/custom", "%1")
        .output()
        .unwrap();
    assert!(
        started.status.success(),
        "{}",
        String::from_utf8_lossy(&started.stderr)
    );
    let record: Value =
        serde_json::from_str(stand.posts(201)[0]["record"].as_str().unwrap()).unwrap();
    assert_eq!(record["agent"], json!("opencode"));
    // Simulate a held worker from before the directory split. An unrelated
    // .ac directory and a saved snapshot must not hide the record or live PID.
    for entry in std::fs::read_dir(format!("{files}/.ac")).unwrap() {
        let entry = entry.unwrap();
        std::fs::rename(entry.path(), Path::new(&files).join(entry.file_name())).unwrap();
    }
    std::fs::write(format!("{files}/status"), b"{}").unwrap();
    let prompt = std::fs::read_to_string(format!("{files}/prompt.txt")).unwrap();
    product_prompt(&prompt);
    assert!(!prompt.contains("commander.key") && prompt.contains("credentials/w5.key"));
    assert_eq!(
        worker(&w, "%9", &["enter", "w5"]).status().unwrap().code(),
        Some(2)
    );
    let mut entered = worker(&w, "%5", &["enter", "w5"]).spawn().unwrap();
    let child = until("the agent mark", || {
        std::fs::read_to_string(format!("{files}/agent"))
            .ok()?
            .parse::<u64>()
            .ok()
    });
    let agent = |state: &str, more: Value| {
        let mut facts = json!({"pid":child,"started":6,"cwd":tree,"task":{"finished_at":9}});
        for (key, value) in more.as_object().into_iter().flatten() {
            facts[key] = value.clone();
        }
        pane("%5", "opencode", "thread-9", state, facts)
    };
    let stands = |panes: Vec<Value>, standing: &str| {
        stand.set(panes);
        assert_eq!(pass(&w), standing);
    };
    let view = w.show();
    let source = view["comments"][0]["source"].clone();
    w.apply("z-manage", "commander", json!({"operation":"grant","session":STARTER,"scope":{"kind":"company"},"capabilities":["manage","work"],"source":source,"reason":"The starter manages this task"}));
    w.apply("main-commission", "commander", json!({"operation":"commission","role":"main","sessions":[STARTER],"scope":{"kind":"company"},"capabilities":["manage","work"],"source":view["comments"][0]["source"],"reason":"Main owns returned conversations"}));
    w.apply("main-bind", STARTER, json!({"operation":"bind","commission":"main-commission","generation":0,"session":STARTER,"reason":"Main is active","evidence":[{"reference":"fixture","observation":"Main is registered"}]}));
    let thread = w.show()["threads"][0].clone();
    w.apply("main-route", "commander", json!({"operation":"assign","thread":thread["id"],"generation":thread["generation"],"expected":thread["basis"]["task"]["expected"],"session":STARTER,"reason":"Fixture"}));
    stands(vec![agent("working", json!({}))], "seen");
    let view = w.show();
    let w5 = view["sessions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["id"] == "w5")
        .unwrap();
    assert_eq!(w5["provider_session"], "thread-9");
    assert_eq!(w5["engine"], "opencode");
    let scope = json!({"kind":"target","key":format!("task:{TASK}")});
    assert_eq!(view["grants"][0]["scope"], scope);
    assert_eq!(view["threads"][0]["session"], "w5");
    w.apply(
        "take",
        "w5",
        json!({"operation":"take","task":TASK,"expected":w.basis()}),
    );
    // Only this pass reads the delayed idle sample. The same session has
    // resumed by the time the supervisor can act on it.
    let finish = super::super::worker_helpers::age_take(&w, TASK);
    let late = agent("idle", json!({"task":{"finished_at":finish}}));
    let (listener, base, readings) = Overlord::unreachable(vec![late.clone()]);
    readings.then(vec![agent("working", json!({"task":null}))]);
    Overlord::run(listener, readings.clone());
    let observed = || {
        let out = pass_command(&w).env("AC_OVERLORD", &base).output().unwrap();
        assert_eq!(super::super::worker_helpers::pass_standing(out), "stalled");
        assert!(readings.posts(200).is_empty());
    };
    observed();
    readings.set(vec![late]);
    observed();
    assert_eq!(super::super::worker_helpers::main_pending(&w, TASK), 0);
    super::super::worker_helpers::check_limits(
        &mut w,
        &stand,
        None,
        |w| {
            w.stop();
            w.start();
        },
        agent("idle", json!({})),
        |w| pass_command(w).output().unwrap(),
    );
    let stands = |panes: Vec<Value>, standing: &str| {
        stand.set(panes);
        assert_eq!(pass(&w), standing);
    };
    let report = |sortie: &str, body: &Value| json!({"operation":"report","task":TASK,"expected":w.basis(),"sortie":sortie,"summary":"Done.","evidence":[{"reference":"note","observation":body}]});
    let read = |key: &str, body: &str| {
        let message = &w.show_as("w5")["comments"][0];
        assert_eq!(message["body"], body);
        let digest = message["amended"]
            .get("digest")
            .unwrap_or(&message["source"]["snapshot"]);
        w.apply(key, "w5", json!({"operation":"acknowledge","thread":message["thread"],"comment":message["id"],"digest":digest}));
        message["body"].clone()
    };
    // The refusal must name the unread comment, its thread and the acknowledge step.
    let unread = |body: &Value| {
        let output = w
            .command("report", "w5", report("ws-take", body))
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&output.stderr);
        let names = [&format!("read request on {TASK} "), "acknowledge request"];
        assert!(
            output.status.code() == Some(2) && names.iter().all(|n| said.contains(*n)),
            "{said}"
        );
    };
    unread(&json!("Done"));
    let original = read("read", "Write a note");
    w.apply(
        "edit",
        "commander",
        json!({"operation":"amend","thread":TASK,"comment":"request","body":"Write a dated note"}),
    );
    unread(&original);
    let corrected = read("reread", "Write a dated note");
    w.apply("report", "w5", report("ws-take", &corrected));
    // A manual worker can take a revision before the supervisor sees the first report.
    let reported = w.show_as(STARTER);
    w.apply("revise", "commander", json!({"operation":"revise","task":TASK,"expected":w.basis(),"title":"Write next","requirements":"Reports again.","consumer":"commander","reason":"Check another draft"}));
    w.apply(
        "again",
        "w5",
        json!({"operation":"take","task":TASK,"expected":w.basis()}),
    );
    stand.set(vec![agent("idle", json!({}))]);
    refuse_stale_pass(&w, reported, "worker task changed before exit");
    assert!(!Path::new(&format!("{files}/exit")).exists());
    stands(vec![], "vanished");
    stands(vec![agent("idle", json!({}))], "stalled");
    assert!(!stand.posts(200).iter().any(|post| post["text"] == "exit"));
    w.apply("next", "w5", report("ws-again", &corrected));
    stands(vec![agent("working", json!({}))], "finishing");
    stands(vec![agent("idle", json!({}))], "finished");
    let exit = stand
        .posts(200)
        .into_iter()
        .find(|post| post["text"].as_str() == Some("exit"))
        .unwrap();
    assert_eq!(exit["pane"], json!("%5"));
    assert_eq!(exit["expect_session_id"], json!("thread-9"));
    assert_eq!(exit["expect_idle"], json!(true));
    std::fs::write(format!("{tree}/go"), "").unwrap();
    assert!(entered.wait().unwrap().success());
    assert_eq!(
        std::fs::read_to_string(format!("{files}/status")).unwrap(),
        "7"
    );
    let seen = std::fs::read_to_string(format!("{tree}/seen")).unwrap();
    assert!(
        seen.starts_with(&format!("{tree}\n"))
            && seen.contains("--model\nexample/custom\n--auto\n--prompt\n"),
        "{seen}"
    );
    std::fs::remove_file(format!("{tree}/seen")).unwrap();
    std::fs::remove_file(format!("{tree}/seen.env")).unwrap();
    std::fs::remove_file(format!("{tree}/go")).unwrap();
    std::fs::write(format!("{tree}/left.txt"), "").unwrap();
    stands(vec![agent("idle", json!({}))], "left_work");
    stand.set(vec![shell(&tree, json!({}))]);
    stands(vec![shell(&tree, json!({}))], "ended");
    stands(vec![], "left_work");
    std::fs::remove_file(format!("{tree}/left.txt")).unwrap();
    stands(vec![], "released");
    let released = w.show();
    assert_eq!(released["threads"][0]["session"], STARTER);
    assert!(
        released["grants"]
            .as_array()
            .unwrap()
            .iter()
            .any(|g| g["id"] == "w5-grant" && g["revoked_at"].is_string())
    );
    assert!(!w.credential("w5").exists() && !Path::new(&files).exists());
}
