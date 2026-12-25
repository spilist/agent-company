use super::*;

pub(super) fn serve_overlord() -> u16 {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let mut stream = stream;
            let (mut seen, mut byte) = (Vec::new(), [0u8; 1]);
            while !seen.ends_with(b"\r\n\r\n") && stream.read_exact(&mut byte).is_ok() {
                seen.push(byte[0]);
            }
            let now = std::time::UNIX_EPOCH.elapsed().unwrap().as_millis() as u64;
            let body = if String::from_utf8_lossy(&seen)
                .to_ascii_lowercase()
                .starts_with("get /api/quotas ")
            {
                json!({"accounts":[
                    {"id":"codex:1a40d318853e04e906f7","provider":"codex","updated_at":now,"windows":[{"remaining":75}]},
                    {"id":"claude:1a40d318853e04e906f7","provider":"claude","updated_at":now,"windows":[{"remaining":75}]}
                ]}).to_string().into_bytes()
            } else {
                br#"{"self":"host-a","peers":[]}"#.to_vec()
            };
            let head = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            let _ = stream
                .write_all(head.as_bytes())
                .and_then(|_| stream.write_all(&body));
        }
    });
    port
}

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
    let first = &slots["slots"][0];
    assert_eq!(
        (&first["slot"], &first["owner"]),
        (&json!(1), &Value::Null),
        "{slots}"
    );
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
