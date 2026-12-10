use super::*;

#[test]
fn reply_command_uses_configured_identity_and_replays_a_request() {
    let w = Workspace::new();
    w.open();
    let thread = w.show()["threads"][0]["id"].as_str().unwrap().to_owned();
    let send = || {
        Command::new(env!("CARGO_BIN_EXE_ac"))
            .args(["workspace", "reply", &thread, "A page reply."])
            .env("AC_WORKSPACE_ENDPOINT", &w.endpoint)
            .env("AC_SESSION_CREDENTIAL", w.credential("worker-a"))
            .env("AC_REPLY_KEY", "reply-replay")
            .output()
            .unwrap()
    };
    let first = success(send());
    assert_eq!(first, success(send()));
    let state = w.show();
    let messages = state["comments"].as_array().unwrap();
    assert_eq!(
        messages
            .iter()
            .filter(|m| m["body"] == "A page reply." && m["actor"] == "worker-a")
            .count(),
        1
    );
}

#[test]
fn reply_command_uses_the_single_live_thread_route_without_environment() {
    let w = Workspace::new();
    w.open();
    let thread = w.show()["threads"][0]["id"].as_str().unwrap().to_owned();
    let routes = w
        .directory
        .path()
        .join("agent-company/replies")
        .join(&thread);
    std::fs::create_dir_all(&routes).unwrap();
    let marker = format!("{}\n{}\n", w.endpoint, w.credential("worker-a").display());
    std::fs::write(routes.join("controller-a"), &marker).unwrap();
    let send = || {
        Command::new(env!("CARGO_BIN_EXE_ac"))
            .args(["workspace", "reply", &thread, "Using the delivered route"])
            .env("XDG_RUNTIME_DIR", w.directory.path())
            .env_remove("AC_WORKSPACE_ENDPOINT")
            .env_remove("AC_SESSION_CREDENTIAL")
            .output()
            .unwrap()
    };
    success(send());
    assert!(
        w.show()["comments"]
            .as_array()
            .unwrap()
            .iter()
            .any(|m| m["body"] == "Using the delivered route" && m["actor"] == "worker-a")
    );
    std::fs::write(routes.join("controller-b"), marker).unwrap();
    let ambiguous = send();
    assert!(!ambiguous.status.success());
    assert!(String::from_utf8_lossy(&ambiguous.stderr).contains("Ambiguous reply route"));
}

#[test]
fn resolve_command_replays_the_exact_observed_message_version() {
    let w = Workspace::new();
    w.open();
    let state = w.show();
    let owed = &state["owed_replies"][0];
    let thread = owed["thread"].as_str().unwrap();
    let source = owed["comment"].as_str().unwrap();
    let digest = owed["digest"].as_str().unwrap();
    let send = || {
        Command::new(env!("CARGO_BIN_EXE_ac"))
            .args([
                "workspace",
                "resolve",
                thread,
                source,
                digest,
                "An informational notice.",
            ])
            .env("AC_WORKSPACE_ENDPOINT", &w.endpoint)
            .env("AC_SESSION_CREDENTIAL", w.credential("worker-a"))
            .env("AC_REPLY_KEY", "resolve-replay")
            .output()
            .unwrap()
    };
    let first = success(send());
    assert_eq!(first, success(send()));
    assert!(w.show()["owed_replies"].as_array().unwrap().is_empty());
}
