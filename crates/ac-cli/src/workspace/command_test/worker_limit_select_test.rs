use super::*;

#[test]
fn known_free_exhaustion_without_go_does_not_start_free_opencode() {
    let mut w = Workspace::empty();
    let root = w.directory.path().to_path_buf();
    seat_loop::project(&root);
    let stand = Overlord::start(&w, vec![]);
    discovery::install(&root, &stand, "opencode");
    record_free_limit_today(&root);
    stand.quotas(quota(ACCOUNT, "go", now_ms(), 0.0, None));
    wait_script(&root);
    w.start();
    seat_loop::ready_task(&w);
    let store = w.store.to_str().unwrap().to_owned();
    let key = w.credential(STARTER).to_str().unwrap().to_owned();
    let out = worker(
        &w,
        "",
        &["start", &store, &w.endpoint, &key, "w5", TASK, "%1"],
    )
    .env("HOME", &root)
    .env("AC_WORKER_MODEL_OPENCODE", "opencode-go/custom")
    .env("AC_WORKER_FREE_MODEL_OPENCODE", "opencode/custom-free")
    .output()
    .unwrap();
    assert!(!out.status.success());
    let error = String::from_utf8_lossy(&out.stderr);
    assert!(error.contains("No enabled worker CLI") && error.contains("exhausted"), "{error}");
    assert!(error.contains("today's recorded free-limit 429"), "{error}");
    assert!(!error.contains("needs its configured model pair"), "{error}");
    assert!(stand.posts(201).is_empty());
}

#[test]
fn a_known_free_limit_today_skips_opencode_and_starts_another_cli() {
    let mut w = Workspace::empty();
    let root = w.directory.path().to_path_buf();
    seat_loop::project(&root);
    let stand = Overlord::start(&w, vec![]);
    discovery::install(&root, &stand, "opencode");
    discovery::install(&root, &stand, "agy");
    record_free_limit_today(&root);
    stand.extensions(vec![
        json!({"id":"opencode","kind":"agent","builtin":true,"enabled":true,"missing_requires":[]}),
        json!({"id":"agy","kind":"agent","builtin":true,"enabled":true,"missing_requires":[]}),
    ]);
    let now = now_ms();
    stand.quotas(json!({"accounts":[
        {"id":ACCOUNT,"provider":"go","updated_at":now,"windows":[
            {"label":"5h","remaining":0},{"label":"7d","remaining":90},{"label":"month","remaining":90}]},
        {"id":"google:1a40d318853e04e906f7","provider":"google","updated_at":now,"windows":[{"remaining":70}]}
    ]}));
    w.start();
    seat_loop::ready_task(&w);
    let tree = root.join("slots/1/tree");
    let files = tree.join(".worker/.ac");
    stand.set(vec![pane(
        "%5",
        "shell",
        "",
        "running",
        json!({"session_id":null,"pid":77,"started":5,"cwd":tree}),
    )]);
    let (stand2, files2, tree2) = (stand.clone(), files.clone(), tree.clone());
    stand.on_create(move || {
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(200));
            let _ = fs::write(files2.join("agent"), "123");
            stand2.set(vec![pane(
                "%5",
                "agy",
                "native-agy",
                "working",
                json!({"pid":123,"started":6,"cwd":tree2,"task":{"finished_at":null},"delivery":"prompt"}),
            )]);
        });
    });
    let store = w.store.to_str().unwrap().to_owned();
    let key = w.credential(STARTER).to_str().unwrap().to_owned();
    let out = worker(
        &w,
        "",
        &["start", &store, &w.endpoint, &key, "w5", TASK, "%1"],
    )
    .env("HOME", &root)
    .env("AC_WORKER_MODEL_OPENCODE", "opencode-go/custom")
    .env("AC_WORKER_FREE_MODEL_OPENCODE", "opencode/custom-free")
    .output()
    .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let record: Value =
        serde_json::from_slice(&fs::read(files.join("worker.json")).unwrap()).unwrap();
    assert_eq!(record["agent"], "agy");
    assert!(record["go_fallback"].is_null());
    assert!(record["free_exhausted"].is_null());
    assert!(!tree.join(".worker/config").exists());
    let cursor = rusqlite::Connection::open(w.store.join("worker-rotation.sqlite")).unwrap();
    let chosen: String = cursor
        .query_row("SELECT agent FROM cursor", [], |row| row.get(0))
        .unwrap();
    assert_eq!(chosen, "agy");
}

#[test]
fn a_release_with_contended_state_lock_retries_and_clears() {
    let f = setup();
    f.register();
    f.take();
    f.reset_quota(quota(ACCOUNT, "go", now_ms(), 0.0, None));
    f.limit("free_limit", now_ms());
    assert!(f.condition().is_some());
    fs::write(f.files.join("exit"), "").unwrap();
    f.stand.set(vec![]);
    let guard = fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .open(f.files.join("free-limit.lock"))
        .unwrap();
    guard.try_lock().unwrap();
    let waiting = f.pass();
    assert_eq!(waiting["act"], "look", "{waiting}");
    assert!(
        waiting["says"]
            .as_str()
            .unwrap_or_default()
            .contains("free-limit board reading could not be cleared"),
        "{waiting}"
    );
    assert!(f.w.credential("w5").exists(), "the key stays while the slot retries");
    drop(guard);
    let released = f.pass();
    assert_eq!(released["act"], "release", "{released}");
    assert!(f.condition().is_none(), "{:?}", f.condition());
    assert!(!f.w.credential("w5").exists(), "the released worker key is removed");
}

#[test]
fn a_contended_release_without_a_limit_row_keeps_the_key_until_retry() {
    let f = setup();
    f.register();
    f.take();
    fs::write(f.files.join("exit"), "").unwrap();
    f.stand.set(vec![]);
    let guard = fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .open(f.files.join("free-limit.lock"))
        .unwrap();
    guard.try_lock().unwrap();
    let waiting = f.pass();
    assert_eq!(waiting["act"], "look", "{waiting}");
    assert!(f.w.credential("w5").exists());
    drop(guard);
    let released = f.pass();
    assert_eq!(released["act"], "release", "{released}");
    assert!(!f.w.credential("w5").exists(), "the released worker key is removed");
}

#[test]
fn a_legacy_go_first_start_uses_the_go_model_argument() {
    let mut w = Workspace::empty();
    let root = w.directory.path().to_path_buf();
    seat_loop::project(&root);
    let stand = Overlord::start(&w, vec![]);
    discovery::install(&root, &stand, "opencode");
    let dir = root.join(".local/share/opencode");
    fs::remove_file(dir.join("opencode.db")).unwrap();
    fs::write(
        dir.join("auth.json"),
        json!({"opencode-go":{"key":"account-private"}}).to_string(),
    )
    .unwrap();
    record_free_limit_today(&root);
    stand.quotas(quota(ACCOUNT, "go", now_ms(), 70.0, None));
    wait_script(&root);
    w.start();
    seat_loop::ready_task(&w);
    let tree = root.join("slots/1/tree");
    let files = tree.join(".worker/.ac");
    stand.set(vec![pane(
        "%5",
        "shell",
        "",
        "running",
        json!({"session_id":null,"pid":77,"started":5,"cwd":tree}),
    )]);
    let (stand2, files2, tree2) = (stand.clone(), files.clone(), tree.clone());
    stand.on_create(move || {
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(200));
            let _ = fs::write(files2.join("agent"), "123");
            stand2.set(vec![pane(
                "%5",
                "opencode",
                "native-free",
                "working",
                json!({"pid":123,"started":6,"cwd":tree2,"task":{"finished_at":null},"delivery":"prompt"}),
            )]);
        });
    });
    let name = "w5";
    let store = w.store.to_str().unwrap().to_owned();
    let key = w.credential(STARTER).to_str().unwrap().to_owned();
    let started = worker(
        &w,
        "",
        &["start", &store, &w.endpoint, &key, name, TASK, "%1"],
    )
    .env("HOME", &root)
    .env("AC_WORKER_MODEL_OPENCODE", "opencode-go/custom")
    .env("AC_WORKER_FREE_MODEL_OPENCODE", "opencode/custom-free")
    .output()
    .unwrap();
    assert!(
        started.status.success(),
        "{}",
        String::from_utf8_lossy(&started.stderr)
    );
    let record: Value =
        serde_json::from_slice(&fs::read(files.join("worker.json")).unwrap()).unwrap();
    assert_eq!(record["agent"], "opencode");
    assert_eq!(record["free_exhausted"], true);
    assert_eq!(record["go_fallback"], true);
    assert_eq!(record["account_binding"]["opencode_db"], false);
    fs::remove_file(files.join("agent")).unwrap();
    let mut entering = worker(&w, "%5", &["enter", name]);
    entering.env("HOME", &root);
    let mut entering = entering.spawn().unwrap();
    let _child = until("the entered legacy child", || {
        let pid = fs::read_to_string(files.join("agent")).ok()?.parse::<u64>().ok()?;
        (pid != 123).then_some(pid)
    });
    until("the entered legacy configuration and argv", || {
        (tree.join(".worker/config").exists() && tree.join(".worker/seen").exists()).then_some(())
    });
    let seen = fs::read_to_string(tree.join(".worker/seen")).unwrap();
    assert!(
        seen.lines().any(|line| line == "opencode-go/custom"),
        "{seen}"
    );
    assert!(!seen.contains("opencode/custom-free"), "{seen}");
    let config: Value =
        serde_json::from_slice(&fs::read(tree.join(".worker/config")).unwrap()).unwrap();
    assert_eq!(
        config,
        json!({"model":"opencode-go/custom","small_model":"opencode-go/custom","enabled_providers":["opencode-go"]})
    );
    fs::write(root.join("stop-opencode"), "").unwrap();
    let _ = entering.wait();
}

#[test]
fn a_model_check_refusal_does_not_blame_go_credit_when_go_is_positive() {
    let mut w = Workspace::empty();
    let root = w.directory.path().to_path_buf();
    seat_loop::project(&root);
    let stand = Overlord::start(&w, vec![]);
    discovery::install(&root, &stand, "opencode");
    record_free_limit_today(&root);
    stand.quotas(quota(ACCOUNT, "go", now_ms(), 70.0, None));
    let path = root.join("bin/opencode");
    fs::write(
        &path,
        concat!(
            "#!", "/bin/sh\n",
            "if [ \"$1\" = \"models\" ]; then printf '%s\\n' opencode/custom-free; exit 0; fi\n",
            "while [ ! -e \"$HOME/stop-opencode\" ]; do sleep 0.05; done\n",
            "exit 0\n",
        ),
    )
    .unwrap();
    fs::set_permissions(&path, PermissionsExt::from_mode(0o755)).unwrap();
    w.start();
    seat_loop::ready_task(&w);
    let store = w.store.to_str().unwrap().to_owned();
    let key = w.credential(STARTER).to_str().unwrap().to_owned();
    let out = worker(
        &w,
        "",
        &["start", &store, &w.endpoint, &key, "w5", TASK, "%1"],
    )
    .env("HOME", &root)
    .env("AC_WORKER_MODEL_OPENCODE", "opencode-go/custom")
    .env("AC_WORKER_FREE_MODEL_OPENCODE", "opencode/custom-free")
    .output()
    .unwrap();
    assert!(!out.status.success());
    let error = String::from_utf8_lossy(&out.stderr);
    assert!(error.contains("model check"), "{error}");
    assert!(!error.contains("today's recorded free-limit"), "{error}");
    assert!(!error.contains("Go credit is unavailable"), "{error}");
    assert!(stand.posts(201).is_empty());
}

#[test]
fn selection_refusal_names_skip_disabled_and_missing_pair_blockers() {
    let mut w = Workspace::empty();
    let root = w.directory.path().to_path_buf();
    seat_loop::project(&root);
    let stand = Overlord::start(&w, vec![]);
    discovery::install(&root, &stand, "opencode");
    stand.quotas(quota(ACCOUNT, "go", now_ms(), 70.0, None));
    w.start();
    seat_loop::ready_task(&w);
    let store = w.store.to_str().unwrap().to_owned();
    let key = w.credential(STARTER).to_str().unwrap().to_owned();
    let attempt = |models: bool, config: Option<Value>| {
        let path = root.join(".config/agent-company/worker-agents.json");
        if let Some(config) = config {
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, config.to_string()).unwrap();
        } else {
            let _ = fs::remove_file(&path);
        }
        let mut command = worker(
            &w,
            "",
            &["start", &store, &w.endpoint, &key, "w5", TASK, "%1"],
        );
        command.env("HOME", &root).env_remove("AC_WORKER_MODEL_OPENCODE");
        command.env_remove("AC_WORKER_FREE_MODEL_OPENCODE");
        if models {
            command
                .env("AC_WORKER_MODEL_OPENCODE", "opencode-go/custom")
                .env("AC_WORKER_FREE_MODEL_OPENCODE", "opencode/custom-free");
        }
        let output = command.output().unwrap();
        assert!(!output.status.success());
        String::from_utf8_lossy(&output.stderr).into_owned()
    };
    let missing = attempt(false, None);
    assert!(
        missing.contains("OpenCode is unavailable") && missing.contains("OpenCode"),
        "{missing}"
    );
    let mismatched = attempt(
        true,
        Some(json!([{"agent":"opencode","account":"go:another","enabled":true}])),
    );
    assert!(
        mismatched.contains("disabled or its login does not match"),
        "{mismatched}"
    );
    let _ = fs::remove_file(root.join(".config/agent-company/worker-agents.json"));
    w.apply(
        "skip",
        "commander",
        json!({"operation":"seat_loop","enabled":false,"skip":["opencode"],"reason":"Fixture skip","expected":0}),
    );
    let skipped = attempt(true, None);
    assert!(skipped.contains("OpenCode is skipped"), "{skipped}");
    assert!(stand.posts(201).is_empty());
}

#[test]
fn a_known_free_exhausted_start_lists_and_checks_the_go_only_configuration() {
    let mut w = Workspace::empty();
    let root = w.directory.path().to_path_buf();
    seat_loop::project(&root);
    let stand = Overlord::start(&w, vec![]);
    discovery::install(&root, &stand, "opencode");
    record_free_limit_today(&root);
    stand.quotas(quota(ACCOUNT, "go", now_ms(), 70.0, None));
    let path = root.join("bin/opencode");
    fs::write(
        &path,
        concat!(
            "#!", "/bin/sh\n",
            "if [ \"$1\" = \"models\" ]; then printf '%s' \"$OPENCODE_CONFIG_CONTENT\" > \"$HOME/models-config\"; printf '%s\\n' opencode-go/custom; exit 0; fi\n",
            "exit 0\n",
        ),
    )
    .unwrap();
    fs::set_permissions(&path, PermissionsExt::from_mode(0o755)).unwrap();
    w.start();
    seat_loop::ready_task(&w);
    let store = w.store.to_str().unwrap().to_owned();
    let key = w.credential(STARTER).to_str().unwrap().to_owned();
    let out = worker(
        &w,
        "",
        &["start", &store, &w.endpoint, &key, "w5", TASK, "%1"],
    )
    .env("HOME", &root)
    .env("AC_REPOSITORIES", root.join("missing-repositories.json"))
    .env("AC_WORKER_MODEL_OPENCODE", "opencode-go/custom")
    .env("AC_WORKER_FREE_MODEL_OPENCODE", "opencode/custom-free")
    .output()
    .unwrap();
    let error = String::from_utf8_lossy(&out.stderr);
    assert!(error.contains("no checkout"), "{error}");
    assert!(!error.contains("model mismatch"), "{error}");
    let config: Value =
        serde_json::from_slice(&fs::read(root.join("models-config")).unwrap()).unwrap();
    assert_eq!(
        config,
        json!({"model":"opencode-go/custom","small_model":"opencode-go/custom","enabled_providers":["opencode-go"]})
    );
    assert_eq!(stand.posts(201).len(), 0);
}

#[test]
fn an_unsaved_pre_request_state_blocks_the_switch_and_a_seeded_uncertainty_survives() {
    use std::os::unix::fs::PermissionsExt;
    let f = setup();
    f.register();
    f.take();
    assert_eq!(f.pass()["act"], "wait");
    let path = f.files.join("free-limit.json");
    let mut permission = fs::metadata(&path).unwrap().permissions();
    permission.set_mode(0o444);
    fs::set_permissions(&path, permission).unwrap();
    f.reset_quota(quota(ACCOUNT, "go", now_ms(), 70.0, None));
    let blocked = f.limit("free_limit", now_ms());
    assert!(
        blocked["says"]
            .as_str()
            .unwrap_or_default()
            .contains("recovery state could not be saved"),
        "{blocked}"
    );
    assert!(f.model_posts().is_empty(), "no request without saved uncertainty");
    assert!(f.condition().is_none());
    let mut permission = fs::metadata(&path).unwrap().permissions();
    permission.set_mode(0o644);
    fs::set_permissions(&path, permission).unwrap();
    f.stand.answers(Some((500, "maybe")));
    let first = f.limit("free_limit", now_ms());
    assert!(first["says"].as_str().unwrap_or_default().contains("outcome is unknown"));
    let id = f.model_posts()[0]["id"].as_str().unwrap().to_owned();
    fs::write(
        &path,
        json!({"episode":id,"state":"uncertain","reason":"Go fallback outcome is unknown; the same request will be retried","condition":true,"clean":true,"had_uncertain":true}).to_string(),
    )
    .unwrap();
    f.stand.answers(Some((409, "agent waits for an answer")));
    let retried = f.pass();
    assert!(
        retried["says"].as_str().unwrap_or_default().contains("outcome is unknown"),
        "{retried}"
    );
    let posts = f.model_posts();
    assert_eq!(posts.len(), 2, "{posts:?}");
    assert_eq!(posts[0]["id"], posts[1]["id"]);
    let saved: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    assert_eq!(saved["state"], "uncertain");
    f.stand.answers(None);
    let done = f.pass();
    assert!(done["says"].as_str().unwrap_or_default().contains("switched to opencode-go/custom"));
    let posts = f.model_posts();
    assert_eq!(posts.len(), 3, "{posts:?}");
    assert_eq!(posts[0]["id"], posts[2]["id"]);
    assert_eq!(posts[0], posts[2]);
}
