use super::super::*;

#[test]
fn watch_publishes_only_approved_diagnostics_and_keeps_owner_notification() {
    let w = Workspace::new();
    let owner = w.apply(
        "owner",
        "commander",
        json!({"operation":"discuss","target":{"kind":"session","id":"worker-b"},"body":"Standing owner conversation","session":"worker-b"}),
    )["result"]["thread"]
        .as_str()
        .unwrap()
        .to_owned();
    let directory = w.directory.path().join("stub");
    std::fs::create_dir(&directory).unwrap();
    let stub = directory.join("ac");
    std::fs::write(
        &stub,
        ["#!", "/bin/sh\nprintf '%s\\n' \"$AC_STUB_OUT\"\nprintf 'stderr-secret\\n' >&2\nexit \"$AC_STUB_EXIT\"\n"].concat(),
    )
    .unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut permissions = std::fs::metadata(&stub).unwrap().permissions();
        permissions.set_mode(0o755);
        std::fs::set_permissions(&stub, permissions).unwrap();
    }
    let stub_settings = w.directory.path().join("stub-settings.env");
    std::fs::write(&stub_settings, "AC_TERMINAL_HOSTS=mac\n").unwrap();
    let checks = w.directory.path().join("checks.json");
    let shell = |script: String| -> Value {
        Value::Array(vec![
            Value::String(["s", "h"].concat()),
            Value::String("-c".into()),
            Value::String(script),
        ])
    };
    let run = |subject: &str, out: &str, code: i32| {
        let secret = "ghp_WatchRawSecret0123456789abcdef";
        std::fs::write(
            &checks,
            json!({"every_seconds":1,"valid_seconds":180,"unknown_seconds":1,"settle_seconds":0,
            "checks":[
                {"subject":subject,"owner":"worker-b","command":[stub.to_str().unwrap(),"workspace","terminal-check","--settings",stub_settings.to_str().unwrap()]},
                {"subject":"arbitrary","owner":"worker-b","command": shell(format!("echo '{secret}'; echo '{secret}' >&2; exit {code}"))},
                {"subject":"mcp","owner":"worker-b","command": shell(format!("printf '%s' '{}'; exit 69", "No local listener. Check the service address and startup log, then retry the read."))},
                {"subject":"mcp-other","owner":"worker-b","command": shell(format!("echo '{secret}'; exit 69"))},
                {"subject":"signal","owner":"worker-b","command": shell(format!("echo '{secret}'; kill -TERM $$"))},
                {"subject":"timeout","owner":"worker-b","command": shell(format!("echo '{secret}'; sleep 20"))},
                {"subject":"start","owner":"worker-b","command":[format!("/nonexistent/{secret}/check")]}
            ]})
            .to_string(),
        )
        .unwrap();
        let output = Command::new(env!("CARGO_BIN_EXE_ac"))
            .args(["workspace", "watch"])
            .arg(&w.endpoint)
            .arg(w.credential("worker-b"))
            .arg(&checks)
            .arg("--once")
            .env("AC_STUB_OUT", out)
            .env("AC_STUB_EXIT", code.to_string())
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        let view = w.show();
        let all = view["conditions"].clone();
        let row = move |subject: &str| {
            all.as_array()
                .unwrap()
                .iter()
                .find(|condition| condition["subject"] == subject)
                .unwrap()
                .clone()
        };
        assert!(!view.to_string().contains(secret), "secret leaked");
        assert!(!view.to_string().contains("stderr-secret"), "stderr leaked");
        (row, secret.to_owned())
    };

    let (row, secret) = run(
        "terminal route",
        "mac browser origin and session list: HTTP 503, expected 200 — could not verify",
        2,
    );
    assert_eq!(row("terminal route")["level"], "unknown");
    assert!(
        row("terminal route")["summary"]
            .as_str()
            .unwrap()
            .contains("mac browser origin")
    );
    assert!(
        !row("terminal route")["summary"]
            .as_str()
            .unwrap()
            .contains(&secret)
    );
    assert_eq!(
        row("arbitrary")["summary"],
        "The check could not tell (exit status: 2)."
    );
    assert_eq!(
        row("mcp")["summary"],
        "No local listener. Check the service address and startup log, then retry the read."
    );
    assert_eq!(
        row("mcp-other")["summary"],
        "The check could not tell (exit status: 69)."
    );
    assert!(
        row("arbitrary")["summary"]
            .as_str()
            .unwrap()
            .starts_with("The check could not tell")
    );
    assert!(
        row("signal")["summary"]
            .as_str()
            .unwrap()
            .starts_with("The check could not tell")
    );
    assert_eq!(
        row("timeout")["summary"],
        "The check did not finish within 10 seconds."
    );
    assert_eq!(
        row("start")["summary"],
        "The check could not start (entity not found)."
    );
    let (row, _) = run("terminal route", "", 2);
    assert_eq!(
        row("terminal route")["summary"],
        "The check could not tell (exit status: 2)."
    );
    let (row, secret) = run(
        "terminal route",
        &format!("failed at private-dir/{secret}"),
        2,
    );
    assert_eq!(
        row("terminal route")["summary"],
        "The check could not tell (exit status: 2)."
    );
    assert!(!w.show().to_string().contains(&secret));
    assert!(!w.show().to_string().contains("private-dir"));
    let posts = w.show()["comments"].as_array().unwrap().clone();
    assert!(!posts.is_empty());
    let fixed =
        "No local listener. Check the service address and startup log, then retry the read.";
    assert!(posts.iter().any(|post| {
        post["body"]
            .as_str()
            .is_some_and(|body| body.contains(fixed))
    }));
    for post in posts {
        assert_eq!(post["thread"], owner.as_str());
        assert!(!post["body"].as_str().unwrap().contains(&secret));
        assert!(!post["body"].as_str().unwrap().contains("stderr-secret"));
    }
}

#[test]
fn watch_endpoint_cases_keep_the_current_board_authority() {
    use std::os::unix::fs::PermissionsExt;
    let w = Workspace::new();
    let directory = w.directory.path().join("endpoint-cases-stub");
    std::fs::create_dir(&directory).unwrap();
    let stub = directory.join("ac");
    std::fs::write(
        &stub,
        [
            "#!",
            "/bin/sh\ncase \"$WATCH_STUB_MODE\" in\n  fail) echo 'mac browser origin and session list: HTTP 404, expected 200 — could not verify'; exit 1;;\n  unknown) echo 'mac browser origin and session list: HTTP 503, expected 200 — could not verify'; exit 2;;\nesac\nif [ \"$3\" != \"$WATCH_CURRENT\" ]; then echo 'wrong endpoint'; exit 1; fi\necho 'board and terminal routes checked'\nexit 0\n",
        ]
        .concat(),
    )
    .unwrap();
    std::fs::set_permissions(&stub, std::fs::Permissions::from_mode(0o755)).unwrap();
    let stub_settings = w.directory.path().join("endpoint-cases-settings.env");
    std::fs::write(&stub_settings, "AC_TERMINAL_HOSTS=mac\n").unwrap();
    let checks = w.directory.path().join("endpoint-cases-checks.json");
    let run = |suffix: &[&str], mode: &str| {
        let mut command = vec![stub.to_str().unwrap(), "workspace", "terminal-check"];
        command.extend_from_slice(suffix);
        command.push("--settings");
        command.push(stub_settings.to_str().unwrap());
        std::fs::write(
            &checks,
            json!({
                "every_seconds": 1,
                "valid_seconds": 180,
                "unknown_seconds": 1,
                "settle_seconds": 0,
                "checks": [{
                    "subject": "terminal route",
                    "owner": "worker-b",
                    "notify_main_if_unowned": true,
                    "command": command,
                }],
            })
            .to_string(),
        )
        .unwrap();
        let output = Command::new(env!("CARGO_BIN_EXE_ac"))
            .args(["workspace", "watch"])
            .arg(&w.endpoint)
            .arg(w.credential("worker-b"))
            .arg(&checks)
            .arg("--once")
            .env("WATCH_STUB_MODE", mode)
            .env("WATCH_CURRENT", &w.endpoint)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        let view = w.show();
        view["conditions"]
            .as_array()
            .unwrap()
            .iter()
            .find(|condition| condition["subject"] == "terminal route")
            .cloned()
            .unwrap()
    };

    let same = run(&[&w.endpoint], "healthy");
    assert_eq!(same["level"], "ok");
    let omitted = run(&[], "healthy");
    assert_eq!(omitted["level"], "ok");
    let different = run(&["https://old.tail.test/agent-company"], "healthy");
    assert_eq!(different["level"], "attention");
    assert_eq!(
        different["summary"],
        "The check names a different board endpoint than this watch."
    );
    let failed = run(&[], "fail");
    assert_eq!(failed["level"], "attention");
    assert!(
        failed["summary"]
            .as_str()
            .unwrap()
            .contains("mac browser origin and session list")
    );
    let unknown = run(&[], "unknown");
    assert_eq!(unknown["level"], "unknown");
    assert!(
        unknown["summary"]
            .as_str()
            .unwrap()
            .contains("mac browser origin and session list")
    );
}
