use super::*;

fn starts_as(mut view: Value, enabled: bool, skip: &[&str]) -> Vec<u8> {
    view["starts"] = json!({"enabled": enabled, "skip": skip, "version": 1});
    view.to_string().into_bytes()
}

#[test]
fn a_switch_or_skip_changed_while_the_wake_opens_work_starts_no_process() {
    for (enabled, skip, act) in [(false, &[][..], "off"), (true, &["codex"][..], "no_cli")] {
        let dir = tempfile::tempdir().unwrap();
        member(dir.path(), "exit 0\n");
        let port = serve_with(move |n| {
            let mut view: Value = serde_json::from_slice(&board(usize::from(n > 1))).unwrap();
            view["uncovered"] = json!({"mission":"m","condition":"c","key":"next-1","thread":"t",
                "basis":{},"revision":1,"consumer":"main"});
            match n {
                0 => starts_as(view, true, &[]),
                1 => json!({"result":{"object":"t0"},"receipt":"x"})
                    .to_string()
                    .into_bytes(),
                _ => starts_as(view, enabled, skip),
            }
        });
        let result = answer(wake(dir.path(), port));
        assert_eq!(result["act"], act, "{result}");
        assert_eq!(result["opened"]["task"], "t0", "{result}");
        assert_eq!(turns(dir.path()), 0);
    }
}

#[test]
fn a_skipped_cli_with_quota_left_starts_only_after_it_is_unskipped() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    member(root, "exit 0\n");
    fs::copy(root.join("bin/codex"), root.join("bin/claude")).unwrap();
    let host = serve_with(|_| br#"{"self":"host-a","peers":[]}"#.to_vec());
    let run = |skip: &'static [&'static str], clis: &str| {
        let port =
            serve_with(move |_| starts_as(serde_json::from_slice(&board(1)).unwrap(), true, skip));
        let mut wake = wake_command(root, port, clis);
        wake.env("AC_OVERLORD", format!("http://127.0.0.1:{host}"));
        let result = answer(wake.spawn().unwrap());
        (result["act"].clone(), result["cli"].clone())
    };
    let none = (json!("no_cli"), Value::Null);
    assert_eq!(run(&["codex"], "codex"), none);
    assert_eq!(run(&["codex@host-a"], "codex"), none);
    let every = &["agy", "claude", "codex", "muse", "opencode", "pi"];
    assert_eq!(run(every, "codex"), (json!("skipped"), Value::Null));
    assert_eq!(turns(root), 0);
    let ran = |cli: &str| (json!("ran"), json!(cli));
    assert_eq!(run(&["codex@host-a"], "codex,claude"), ran("claude"));
    assert_eq!(run(&["codex@host-b"], "codex"), ran("codex"));
    assert_eq!(run(&[], "codex"), ran("codex"));
}

#[test]
fn a_cli_that_this_machine_does_not_enable_starts_no_turn() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    member(root, "exit 0\n");
    let local = root.join(".config/agent-company/worker-agents.json");
    fs::create_dir_all(local.parent().unwrap()).unwrap();
    let login = json!({"tokens":{"account_id":"account-private"}});
    fs::write(root.join("auth.json"), login.to_string()).unwrap();
    let entry = |enabled: bool| {
        json!([{"agent":"codex","account":"codex:1a40d318853e04e906f7","enabled":enabled}])
            .to_string()
    };
    for (entries, act) in [
        (entry(false), "no_cli"),
        ("[]".to_owned(), "no_cli"),
        ("{".to_owned(), "unreadable"),
        (entry(true), "ran"),
    ] {
        fs::write(&local, &entries).unwrap();
        let port = serve_with(|_| starts_as(serde_json::from_slice(&board(1)).unwrap(), true, &[]));
        let mut wake = wake_command(root, port, "codex");
        let result = answer(wake.env("CODEX_HOME", root).spawn().unwrap());
        assert_eq!(result["act"], act, "{entries} {result}");
        assert_eq!(turns(root), usize::from(act == "ran"));
    }
}

#[test]
fn a_switch_turned_off_while_the_slot_is_prepared_starts_no_process_and_frees_the_slot() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    member(root, "exit 0\n");
    let prepared = root.join("slots/1/tree");
    let port = serve_with(move |_| {
        let view = serde_json::from_slice(&board(1)).unwrap();
        starts_as(view, !prepared.exists(), &[])
    });
    let result = answer(wake(root, port));
    assert_eq!(result["act"], "off", "{result}");
    assert!(root.join("slots/1/tree").exists(), "{result}");
    assert_eq!(turns(root), 0);
    let mut slots = Command::new(env!("CARGO_BIN_EXE_ac"));
    let slots = slots
        .args(["slot", "list"])
        .env("AC_SLOTS", root.join("slots"));
    let slots: Value = serde_json::from_slice(&slots.output().unwrap().stdout).unwrap();
    assert_eq!(slots["slots"][0]["owner"], Value::Null, "{slots}");
}

#[test]
fn withheld_ready_work_opens_no_new_goal_work() {
    let mut view: Value = serde_json::from_slice(&board(0)).unwrap();
    view["selection"] = json!([{"task":"held","phase":"ready","candidate":false,
        "route":"assigned","blocked":[{"code":"routed_elsewhere"}]}]);
    view["uncovered"] = json!({"mission":"m","condition":"c","key":"next-1","thread":"t",
        "basis":{},"revision":1,"consumer":"main"});
    let dir = tempfile::tempdir().unwrap();
    bare(dir.path());
    let calls = Arc::new(AtomicUsize::new(0));
    let count = calls.clone();
    let port = serve_with(move |_| {
        count.fetch_add(1, Ordering::SeqCst);
        view.to_string().into_bytes()
    });
    let result = answer(wake(dir.path(), port));
    assert_eq!(result["act"], "idle", "{result}");
    assert!(result["opened"].is_null(), "{result}");
    assert_eq!(calls.load(Ordering::SeqCst), 1);
}
