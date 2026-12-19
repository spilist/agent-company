use super::*;

#[test]
fn a_quota_feed_outage_blocks_switch_with_the_unavailable_reason() {
    let f = setup();
    f.register();
    f.take();
    f.stand.quota_feed(|| None);
    let output = f.limit("free_limit", now_ms());
    assert!(
        output["says"]
            .as_str()
            .unwrap_or_default()
            .contains("Go quota feed is unavailable"),
        "{output}"
    );
    assert!(f.model_posts().is_empty());
    assert!(
        f.condition().unwrap()["summary"]
            .as_str()
            .unwrap()
            .contains("Go quota feed is unavailable")
    );
}

#[test]
fn a_changed_login_blocks_switch() {
    let f = setup();
    f.register();
    f.take();
    let db = rusqlite::Connection::open(f.root.join(".local/share/opencode/opencode.db")).unwrap();
    db.execute(
        "UPDATE credential SET value=?1 WHERE integration_id='opencode-go' AND active=1",
        [json!({"type":"key","key":"another"}).to_string()],
    )
    .unwrap();
    let output = f.limit("free_limit", now_ms());
    assert!(
        output["says"]
            .as_str()
            .unwrap_or_default()
            .contains("the OpenCode login no longer matches the start"),
        "{output}"
    );
    assert!(f.model_posts().is_empty());
    assert!(f.condition().is_some());
}

#[test]
fn missing_entry_and_selection_records_never_enable_go() {
    let f = setup();
    f.register();
    f.take();
    let path = f.files.join("worker.json");
    let mut record: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    record.as_object_mut().unwrap().remove("entry_go_fallback");
    fs::write(&path, record.to_string()).unwrap();
    let output = f.limit("free_limit", now_ms());
    assert!(
        output["says"].as_str().unwrap_or_default().contains("Go was not recorded at entry"),
        "{output}"
    );
    assert!(f.model_posts().is_empty());
    assert!(f.condition().is_some());

    let f = setup_with(false, true, false);
    let config: Value =
        serde_json::from_slice(&fs::read(f.tree.join(".worker/config")).unwrap()).unwrap();
    assert_eq!(config["enabled_providers"], json!(["opencode"]));
    f.register();
    f.take();
    f.reset_quota(quota(ACCOUNT, "go", now_ms(), 70.0, None));
    let output = f.limit("free_limit", now_ms());
    assert!(
        output["says"].as_str().unwrap_or_default().contains("Go was not enabled at entry"),
        "{output}"
    );
    assert!(f.model_posts().is_empty());

    let f = setup_with(true, false, false);
    f.register();
    f.take();
    f.reset_quota(quota(ACCOUNT, "go", now_ms(), 70.0, None));
    let output = f.limit("free_limit", now_ms());
    assert!(
        output["says"]
            .as_str()
            .unwrap_or_default()
            .contains("Go fallback was not selected for this start"),
        "{output}"
    );
    assert!(f.model_posts().is_empty());

    let f = setup_with(false, false, true);
    f.register();
    f.take();
    f.reset_quota(quota(ACCOUNT, "go", now_ms(), 70.0, None));
    let output = f.limit("free_limit", now_ms());
    assert!(
        output["says"]
            .as_str()
            .unwrap_or_default()
            .contains("no automatic Go fallback is recorded for this start"),
        "{output}"
    );
    assert!(f.model_posts().is_empty());
}

#[test]
fn generic_limits_are_not_free_limit_recovery() {
    let f = setup();
    f.register();
    f.take();
    for kind in ["rate_limit", "go_limit"] {
        let output = f.limit(kind, now_ms());
        assert_eq!(output["standing"], "stalled", "{output}");
        let says = output["says"].as_str().unwrap_or_default();
        assert!(!says.contains("OpenCode free limit (429)"), "{says}");
        assert!(f.model_posts().is_empty(), "{kind}: {:?}", f.model_posts());
        assert!(f.condition().is_none(), "{kind}: {:?}", f.condition());
    }
}

#[test]
fn a_refused_or_uncertain_switch_has_the_defined_retry_outcome() {
    let f = setup();
    f.register();
    f.take();
    f.stand.answers(Some((409, "pane does not run the expected idle OpenCode session")));
    let first = f.limit("free_limit", now_ms());
    assert!(
        first["says"]
            .as_str()
            .unwrap_or_default()
            .contains("Go fallback refused"),
        "{first}"
    );
    assert_eq!(f.model_posts().len(), 1);
    f.stand.answers(None);
    let second = f.pass();
    assert!(second["says"].as_str().unwrap_or_default().contains("Go fallback refused"));
    assert_eq!(f.model_posts().len(), 1, "a definite refusal is not retried");
    assert!(f.condition().unwrap()["summary"].as_str().unwrap().contains("Go fallback refused"));

    let f = setup();
    f.register();
    f.take();
    f.stand.answers(Some((500, "maybe")));
    let first = f.limit("free_limit", now_ms());
    assert!(
        first["says"].as_str().unwrap_or_default().contains("outcome is unknown"),
        "{first}"
    );
    let posts = f.model_posts();
    assert_eq!(posts.len(), 1);
    let saved: Value =
        serde_json::from_slice(&fs::read(f.files.join("free-limit.json")).unwrap()).unwrap();
    assert_eq!(saved["state"], "uncertain");
    assert!(f.condition().is_some());
    f.reset_quota(quota(ACCOUNT, "go", now_ms(), 0.0, None));
    let blocked = f.pass();
    assert!(
        blocked["says"].as_str().unwrap_or_default().contains("Go fallback unavailable"),
        "{blocked}"
    );
    assert_eq!(f.model_posts().len(), 1);
    let saved: Value =
        serde_json::from_slice(&fs::read(f.files.join("free-limit.json")).unwrap()).unwrap();
    assert_eq!(saved["state"], "blocked");
    assert_eq!(saved["had_uncertain"], true);
    f.reset_quota(quota(ACCOUNT, "go", now_ms(), 70.0, None));
    f.stand.answers(Some((409, "agent waits for an answer")));
    let busy = f.pass();
    assert!(busy["says"].as_str().unwrap_or_default().contains("outcome is unknown"), "{busy}");
    let posts = f.model_posts();
    assert_eq!(posts.len(), 2, "{posts:?}");
    assert_eq!(posts[0]["id"], posts[1]["id"]);
    let saved: Value =
        serde_json::from_slice(&fs::read(f.files.join("free-limit.json")).unwrap()).unwrap();
    assert_eq!(saved["state"], "uncertain");
    f.stand.answers(Some((409, "pane is in a tmux mode")));
    let mode = f.pass();
    assert!(mode["says"].as_str().unwrap_or_default().contains("outcome is unknown"), "{mode}");
    let posts = f.model_posts();
    assert_eq!(posts.len(), 3, "{posts:?}");
    assert_eq!(posts[0]["id"], posts[2]["id"]);
    f.stand.answers(None);
    let second = f.pass();
    assert!(second["says"].as_str().unwrap_or_default().contains("switched to opencode-go/custom"), "{second}");
    let posts = f.model_posts();
    assert_eq!(posts.len(), 4, "{posts:?}");
    assert_eq!(posts[0]["id"], posts[3]["id"]);
    assert_eq!(posts[0], posts[3], "the retry sends the identical request");
    let saved: Value =
        serde_json::from_slice(&fs::read(f.files.join("free-limit.json")).unwrap()).unwrap();
    assert_eq!(saved["state"], "done");
    assert!(f.condition().is_none(), "{:?}", f.condition());
    f.pass();
    assert_eq!(f.model_posts().len(), 4);
}

#[test]
fn a_held_episode_lock_skips_recovery_without_side_effects() {
    let f = setup();
    f.register();
    f.take();
    let guard = fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .open(f.files.join("free-limit.lock"))
        .unwrap();
    guard.try_lock().unwrap();
    let output = f.limit("free_limit", now_ms());
    assert_eq!(output["standing"], "stalled", "{output}");
    assert!(!output["says"].as_str().unwrap().contains("OpenCode free limit (429)"), "{output}");
    assert!(f.model_posts().is_empty());
    assert!(f.condition().is_none());
    drop(guard);
    let retry = f.pass();
    assert!(retry["says"].as_str().unwrap_or_default().contains("switched to opencode-go/custom"), "{retry}");
    assert_eq!(f.model_posts().len(), 1);
}

#[test]
fn a_blocked_episode_recovers_when_credit_returns_and_a_new_episode_resets_failure() {
    let f = setup();
    f.register();
    f.take();
    let now = now_ms();
    f.reset_quota(quota(ACCOUNT, "go", now, 0.0, None));
    let blocked = f.limit("free_limit", now);
    assert!(blocked["says"].as_str().unwrap().contains("Go balance is exhausted"));
    assert!(f.model_posts().is_empty());
    let saved: Value =
        serde_json::from_slice(&fs::read(f.files.join("free-limit.json")).unwrap()).unwrap();
    assert_eq!(saved["state"], "blocked");
    assert!(f.condition().is_some());
    f.reset_quota(quota(ACCOUNT, "go", now_ms(), 70.0, None));
    let recovered = f.pass();
    assert!(
        recovered["says"]
            .as_str()
            .unwrap()
            .contains("switched to opencode-go/custom"),
        "{recovered}"
    );
    assert_eq!(f.model_posts().len(), 1);
    assert!(f.condition().is_none(), "{:?}", f.condition());

    let f = setup();
    f.register();
    f.take();
    f.stand.answers(Some((409, "refused first episode")));
    let first = f.limit("free_limit", now_ms());
    assert!(first["says"].as_str().unwrap().contains("Go fallback refused"));
    let first_posts = f.model_posts();
    assert_eq!(first_posts.len(), 1);
    let first_id = first_posts[0]["id"].clone();
    f.stand.answers(None);
    let later = now_ms() + 5;
    f.stand.set(vec![f.pane(
        "idle",
        json!({"finished_at":later,"terminal":{"kind":"free_limit","after_seq":1,"failed_at":later,"retry_after_ms":1000}}),
    )]);
    let next = f.pass();
    assert!(
        next["says"].as_str().unwrap().contains("switched to opencode-go/custom"),
        "{next}"
    );
    let posts = f.model_posts();
    assert_eq!(posts.len(), 2, "{posts:?}");
    let next_id = posts
        .iter()
        .map(|post| post["id"].clone())
        .find(|id| *id != first_id)
        .expect("a new episode uses its own request id");
    let saved: Value =
        serde_json::from_slice(&fs::read(f.files.join("free-limit.json")).unwrap()).unwrap();
    assert_eq!(saved["episode"], next_id);
    assert_eq!(saved["state"], "done");
    assert!(f.condition().is_none());
}

#[test]
fn a_state_change_during_the_quota_read_stops_before_the_switch() {
    let f = setup();
    f.register();
    f.take();
    let now = now_ms();
    f.stand.set(vec![f.limit_pane("free_limit", now)]);
    let request = f.root.join("cancel-request.json");
    let cancel = json!({
        "key": "cancel-race",
        "command": {"operation":"cancel","task":TASK,"expected":f.w.basis(),"reason":"Race"}
    });
    fs::write(&request, cancel.to_string()).unwrap();
    let endpoint = f.w.endpoint.clone();
    let credential = f.w.credential("commander");
    let done = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let once = done.clone();
    f.stand.quota_feed(move || {
        if !once.swap(true, std::sync::atomic::Ordering::SeqCst) {
            let out = Command::new(env!("CARGO_BIN_EXE_ac"))
                .args(["workspace", "apply", &endpoint])
                .arg(&credential)
                .arg(&request)
                .output()
                .unwrap();
            assert!(
                out.status.success(),
                "{}",
                String::from_utf8_lossy(&out.stderr)
            );
        }
        Some(quota(ACCOUNT, "go", now_ms(), 70.0, None))
    });
    let store = f.w.store.to_str().unwrap().to_owned();
    let key = f.w.credential(STARTER).to_str().unwrap().to_owned();
    let out = worker(
        &f.w,
        "",
        &["pass", &store, &f.w.endpoint, &key, &f.name],
    )
    .env("HOME", &f.root)
    .output()
    .unwrap();
    assert!(!out.status.success(), "the canceled wait refuses the pass");
    assert!(
        f.model_posts().is_empty(),
        "a changed task never reaches Overlord: {:?}",
        f.model_posts()
    );
    let row = f.condition().expect("a blocked board reading");
    let summary = row["summary"].as_str().unwrap();
    assert!(
        summary.contains("the worker task or take changed before recovery"),
        "{summary}"
    );
    let saved: Value =
        serde_json::from_slice(&fs::read(f.files.join("free-limit.json")).unwrap()).unwrap();
    assert_eq!(saved["state"], "blocked");
}

#[test]
fn an_old_overlord_without_model_switch_capability_blocks_before_posting() {
    let f = setup();
    f.register();
    f.take();
    f.stand.extensions(vec![]);
    let output = f.limit("free_limit", now_ms());
    let says = output["says"].as_str().unwrap_or_default();
    assert!(says.contains("does not support OpenCode model switches"), "{output}");
    assert!(f.model_posts().is_empty());
    let row = f.condition().expect("a blocked board reading");
    assert!(row["summary"].as_str().unwrap().contains("does not support OpenCode model switches"));
    let saved: Value =
        serde_json::from_slice(&fs::read(f.files.join("free-limit.json")).unwrap()).unwrap();
    assert_eq!(saved["state"], "blocked");
}

#[test]
fn a_hand_released_slot_sweep_retracts_the_worker_limit_condition() {
    let f = setup();
    f.register();
    f.take();
    f.reset_quota(quota(ACCOUNT, "go", now_ms(), 0.0, None));
    let output = f.limit("free_limit", now_ms());
    assert!(output["says"].as_str().unwrap_or_default().contains("Go balance is exhausted"));
    assert!(f.condition().is_some());
    let slots = Command::new(env!("CARGO_BIN_EXE_ac"))
        .args(["slot", "list"])
        .env("AC_SLOTS", f.root.join("slots"))
        .output()
        .unwrap();
    assert!(slots.status.success());
    let listed: Value = serde_json::from_slice(&slots.stdout).unwrap();
    let token = listed["slots"]
        .as_array()
        .unwrap()
        .iter()
        .find(|slot| slot["owner"] == "w5")
        .and_then(|slot| slot["token"].as_str())
        .expect("the held slot token")
        .to_owned();
    let released = Command::new(env!("CARGO_BIN_EXE_ac"))
        .args(["slot", "release", &token, "--discard"])
        .env("AC_SLOTS", f.root.join("slots"))
        .output()
        .unwrap();
    assert!(released.status.success(), "{}", String::from_utf8_lossy(&released.stderr));
    let store = f.w.store.to_str().unwrap().to_owned();
    let endpoint = f.w.endpoint.clone();
    let key = f.w.credential(STARTER).to_str().unwrap().to_owned();
    let out = worker(&f.w, "", &["pass", &store, &endpoint, &key, &f.name])
        .env("HOME", &f.root)
        .output()
        .unwrap();
    assert!(!out.status.success(), "the slot is gone, so the pass itself fails");
    assert!(
        f.condition().is_none(),
        "the ended-claim sweep removes the worker reading: {:?}",
        f.condition()
    );
    assert!(!f.w.credential("w5").exists(), "the sweep removes the ended worker key");
}

#[test]
fn a_first_prompt_free_limit_before_take_recovers_or_shows_the_reason() {
    let f = setup();
    f.reset_quota(quota(ACCOUNT, "go", now_ms(), 70.0, None));
    f.stand.set(vec![f.limit_pane("free_limit", now_ms())]);
    let registered = f.pass();
    assert_eq!(registered["act"], "register", "{registered}");
    assert!(f.model_posts().is_empty());
    let switched = f.pass();
    assert_eq!(switched["standing"], "finished", "{switched}");
    assert_eq!(switched["act"], "look", "{switched}");
    let says = switched["says"].as_str().unwrap_or_default();
    assert!(says.contains("switched to opencode-go/custom and queued continuation"), "{says}");
    assert!(says.contains("no exit was typed") && !says.contains("Typing the exit text"), "{says}");
    let posts = f.model_posts();
    assert_eq!(posts.len(), 1, "{posts:?}");
    assert_eq!(posts[0]["model"], json!({"providerID":"opencode-go","id":"custom"}));
    assert_eq!(posts[0]["text"], CONTINUE);
    assert!(posts[0]["id"].as_str().unwrap().starts_with("worker-limit-"));
    let saved: Value =
        serde_json::from_slice(&fs::read(f.files.join("free-limit.json")).unwrap()).unwrap();
    assert_eq!(saved["episode"], posts[0]["id"]);
    assert_eq!(saved["state"], "done");
    assert!(f.condition().is_none(), "{:?}", f.condition());
    assert!(!f.stand.posts(200).iter().any(|post| post["text"] == "exit"));
    f.working();
    let waiting = f.pass();
    assert_eq!(waiting["act"], "wait", "{waiting}");
    assert_eq!(f.model_posts().len(), 1);

    let f = setup();
    f.reset_quota(quota(ACCOUNT, "go", now_ms(), 0.0, None));
    f.stand.set(vec![f.limit_pane("free_limit", now_ms())]);
    assert_eq!(f.pass()["act"], "register");
    let blocked = f.pass();
    assert_eq!(blocked["standing"], "finished", "{blocked}");
    assert_eq!(blocked["act"], "look", "{blocked}");
    let blocked_says = blocked["says"].as_str().unwrap_or_default();
    assert!(blocked_says.contains("Go balance is exhausted"), "{blocked}");
    assert!(blocked_says.contains("no exit was typed") && !blocked_says.contains("Typing the exit text"), "{blocked_says}");
    assert!(f.model_posts().is_empty());
    let row = f.condition().expect("a pre-take board reason");
    assert_eq!(row["session"], "w5");
    assert!(row["summary"].as_str().unwrap().contains("Go balance is exhausted"));
    assert!(!f.stand.posts(200).iter().any(|post| post["text"] == "exit"));
}

#[test]
fn a_lost_state_file_still_retracts_the_published_condition() {
    let f = setup();
    f.register();
    f.take();
    f.reset_quota(quota(ACCOUNT, "go", now_ms(), 0.0, None));
    f.limit("free_limit", now_ms());
    assert!(f.condition().is_some());
    fs::write(f.files.join("free-limit.json"), b"{broken").unwrap();
    f.working();
    let clean = f.pass();
    assert_eq!(clean["act"], "wait", "{clean}");
    assert!(f.condition().is_none(), "{:?}", f.condition());
    let saved: Value =
        serde_json::from_slice(&fs::read(f.files.join("free-limit.json")).unwrap()).unwrap();
    assert_eq!(saved["condition"], false);
    assert_eq!(saved["clean"], true);
}

#[test]
fn a_failed_intent_save_does_not_publish_a_board_reading() {
    use std::os::unix::fs::PermissionsExt;
    let f = setup();
    f.register();
    f.take();
    let clean = f.pass();
    assert_eq!(clean["act"], "wait", "{clean}");
    let path = f.files.join("free-limit.json");
    let prior: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    assert_eq!(prior["clean"], true);
    let mut permission = fs::metadata(&path).unwrap().permissions();
    permission.set_mode(0o444);
    fs::set_permissions(&path, permission).unwrap();
    f.reset_quota(quota(ACCOUNT, "go", now_ms(), 0.0, None));
    let blocked = f.limit("free_limit", now_ms());
    assert!(blocked["says"].as_str().unwrap_or_default().contains("Go balance is exhausted"));
    assert!(f.condition().is_none(), "no board reading without saved intent");
    let mut permission = fs::metadata(&path).unwrap().permissions();
    permission.set_mode(0o644);
    fs::set_permissions(&path, permission).unwrap();
    let retried = f.pass();
    assert!(retried["says"].as_str().unwrap_or_default().contains("Go balance is exhausted"));
    assert!(f.condition().is_some());
}
