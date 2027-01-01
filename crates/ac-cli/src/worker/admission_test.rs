use super::*;

fn starts_as(mut view: Value, enabled: bool, skip: &[&str]) -> Vec<u8> {
    view["starts"] = json!({"enabled": enabled, "skip": skip, "models": {}, "version": 1});
    view.to_string().into_bytes()
}

#[test]
fn a_skipped_cli_with_quota_left_starts_only_after_it_is_unskipped() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    member(root, "exit 0\n");
    fs::copy(root.join("bin/codex"), root.join("bin/claude")).unwrap();
    let host = serve_overlord();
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
    let broken = serve_with(|_| {
        let mut view: Value = serde_json::from_slice(&board(1)).unwrap();
        view["starts"] = json!({"enabled": "yes"});
        view.to_string().into_bytes()
    });
    assert_eq!(answer(wake(root, broken))["act"], "unreadable");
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
    let entry = |account: &str| json!([{"agent":"codex","account":account}]).to_string();
    for (entries, act) in [
        (entry("codex:other"), "no_cli"),
        ("[]".to_owned(), "no_cli"),
        ("{".to_owned(), "unreadable"),
        (entry("codex:1a40d318853e04e906f7"), "ran"),
    ] {
        let before = turns(root);
        fs::write(&local, &entries).unwrap();
        let port = serve_with(|_| starts_as(serde_json::from_slice(&board(1)).unwrap(), true, &[]));
        let mut wake = wake_command(root, port, "codex");
        let result = answer(wake.env("CODEX_HOME", root).spawn().unwrap());
        assert_eq!(result["act"], act, "{entries} {result}");
        assert_eq!(turns(root) - before, usize::from(act == "ran"));
    }
}

#[test]
fn a_switch_turned_off_while_the_slot_is_prepared_starts_no_process_and_frees_the_slot() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    member(root, "exit 0\n");
    for stop_at in [1, 3] {
        let port = serve_with(move |n| {
            starts_as(serde_json::from_slice(&board(1)).unwrap(), n < stop_at, &[])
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
        let first = &slots["slots"][0];
        assert_eq!(
            (&first["slot"], &first["owner"]),
            (&json!(1), &Value::Null),
            "{slots}"
        );
    }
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

#[test]
fn an_unread_message_wakes_its_waiting_task_three_times_and_a_new_one_again() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let exit = root.join("exit");
    let receipt = root.join("report");
    let prompt = root.join("prompt");
    member(
        root,
        &format!(
            "echo \"$@\" > {}\ncode=$(cat {})\ncase $code in\n7) echo new > {};;\n8) echo > {};;\nesac\nexit \"$code\"\n",
            prompt.display(),
            exit.display(),
            receipt.display(),
            receipt.display()
        ),
    );
    let unread = Arc::new(std::sync::Mutex::new(json!(["m1"])));
    let shown = unread.clone();
    let updated = AtomicUsize::new(0);
    let port = serve_with(move |_| {
        let mut task = waiting("w", "s", &shown.lock().unwrap(), false);
        let row = &mut task["journal"]["tasks"][0];
        let report = fs::read_to_string(&receipt).unwrap_or_else(|_| "old".into());
        row["latest_report"] = json!(report.trim());
        if report.trim() == "new" && updated.fetch_add(1, Ordering::SeqCst) == 0 {
            row["unread"] = json!(["edit-2"]);
        }
        task.to_string().into_bytes()
    });
    for (code, ids, act) in [
        ("1", json!(["m1"]), "ran"),
        ("0", json!(["m1"]), "ran"),
        ("0", json!(["m1"]), "ran"),
        ("0", json!(["m1"]), "ran"),
        ("0", json!(["m1"]), "idle"),
        ("0", json!(["m1", "m2"]), "ran"),
        ("0", json!(["m1"]), "idle"),
        ("0", json!(["edit-1"]), "ran"),
        ("7", json!(["edit-1"]), "ran"),
        ("0", json!(["edit-1"]), "idle"),
        ("0", json!(["edit-2"]), "ran"),
        ("8", json!(["edit-2"]), "ran"),
        ("0", json!(["edit-2"]), "ran"),
        ("0", json!(["edit-2"]), "ran"),
        ("0", json!(["edit-2"]), "idle"),
    ] {
        fs::write(&exit, code).unwrap();
        *unread.lock().unwrap() = ids.clone();
        let result = answer(wake(root, port));
        assert_eq!(result["act"], act, "{code} {ids}: {result}");
        let spent = result["offers_spent"] == json!([format!("w: {}", ids[0].as_str().unwrap())]);
        assert_eq!(spent, act == "idle", "{result}");
    }
    let message = fs::read_to_string(prompt).unwrap();
    assert!(message.contains("keep the existing wait") && message.contains("without another wait"));
    assert!(message.contains("fetch from origin and check again before deciding"));
}
#[test]
fn a_killed_wake_uses_up_its_offer() {
    let dir = tempfile::tempdir().unwrap();
    let turn = dir.path().join("turn");
    let named = format!("echo /proc/$$ /proc/$PPID > {}", turn.display());
    let dying = "kill -9 $(cut -d' ' -f4 /proc/$PPID/stat) -$PPID";
    member(dir.path(), &format!("{named}\n{dying}\n"));
    let port = serve_with(|_| {
        waiting("w", "s", &json!(["m1"]), false)
            .to_string()
            .into_bytes()
    });
    for _ in 0..3 {
        assert!(!wake(dir.path(), port).wait().unwrap().success());
        let last = fs::read_to_string(&turn).unwrap();
        let gone = |_| {
            std::thread::sleep(Duration::from_millis(5));
            !last.split_whitespace().any(|p| Path::new(p).exists())
        };
        assert!((0..4000).any(gone), "{last}");
    }
    let result = answer(wake(dir.path(), port));
    assert_eq!(result["offers_spent"], json!(["w: m1"]), "{result}");
}
