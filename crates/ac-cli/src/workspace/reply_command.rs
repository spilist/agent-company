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
fn ask_command_creates_a_level_zero_decision_in_one_line_like_reply() {
    let w = Workspace::new();
    w.open();
    let thread = w.apply("intent", "commander", json!({"operation":"discuss","target":{"kind":"main"},"body":"Own this journey.","session":null}))["result"]["thread"].as_str().unwrap().to_owned();
    w.apply("commission", "commander", json!({"operation":"commission","role":"main","sessions":["worker-a","worker-b"],"scope":{"kind":"company"},"capabilities":["create","work","manage","assess","publish"],"source":w.show()["comments"][0]["source"],"reason":"Bounded fixture standing responsibility"}));
    w.apply("bind-a", "worker-a", json!({"operation":"bind","commission":"commission","generation":0,"session":"worker-a","reason":"Reconstruct outstanding responsibilities","evidence":[{"reference":"fixture provider enrollment","observation":"The named session is registered."}]}));
    let send = || {
        Command::new(env!("CARGO_BIN_EXE_ac"))
            .args([
                "workspace",
                "ask",
                &thread,
                "Which boundary should this cover?",
            ])
            .env("AC_WORKSPACE_ENDPOINT", &w.endpoint)
            .env("AC_SESSION_CREDENTIAL", w.credential("worker-a"))
            .env("AC_REPLY_KEY", "ask-replay")
            .output()
            .unwrap()
    };
    success(send());
    success(send()); // identical retry confirms the landed ask instead of duplicating it
    let state = w.show();
    assert_eq!(
        state["questions"].as_array().unwrap().len(),
        1,
        "ask writes one question record: {state}",
    );
    assert_eq!(
        state["decisions"].as_array().unwrap().len(),
        1,
        "the decision is the level-0 decision: {state}",
    );
}

#[test]
fn ask_without_manage_is_refused_identically_to_a_direct_question() {
    let w = Workspace::new();
    w.open();
    w.apply(
        "register-c",
        "commander",
        json!({"operation":"register","session":"tester-c","engine":"plain","provider_session":"fixture-tester-c","label":"tester-c"}),
    );
    assert!(
        Command::new(env!("CARGO_BIN_EXE_ac"))
            .args(["workspace", "key"])
            .arg(&w.store)
            .arg("tester-c")
            .output()
            .unwrap()
            .status
            .success()
    );
    let thread = w.show()["threads"][0]["id"].as_str().unwrap().to_owned();
    let reply = Command::new(env!("CARGO_BIN_EXE_ac"))
        .args([
            "workspace",
            "reply",
            &thread,
            "A plain reply needs no manage.",
        ])
        .env("AC_WORKSPACE_ENDPOINT", &w.endpoint)
        .env("AC_SESSION_CREDENTIAL", w.credential("tester-c"))
        .env("AC_REPLY_KEY", "reply-c")
        .output()
        .unwrap();
    assert!(reply.status.success(), "participant comment still works");
    let ask = Command::new(env!("CARGO_BIN_EXE_ac"))
        .args([
            "workspace",
            "ask",
            &thread,
            "Which boundary should this cover?",
        ])
        .env("AC_WORKSPACE_ENDPOINT", &w.endpoint)
        .env("AC_SESSION_CREDENTIAL", w.credential("tester-c"))
        .env("AC_REPLY_KEY", "ask-c")
        .output()
        .unwrap();
    assert!(!ask.status.success(), "ask inherits the question guards");
    assert!(w.show()["questions"].as_array().unwrap().is_empty());
}

#[test]
fn ask_retry_after_a_basis_move_confirms_without_duplicating_or_mismatching() {
    let w = Workspace::new();
    w.open();
    let thread = w.apply("intent", "commander", json!({"operation":"discuss","target":{"kind":"main"},"body":"Own this journey.","session":null}))["result"]["thread"].as_str().unwrap().to_owned();
    w.apply("commission", "commander", json!({"operation":"commission","role":"main","sessions":["worker-a","worker-b"],"scope":{"kind":"company"},"capabilities":["create","work","manage","assess","publish"],"source":w.show()["comments"][0]["source"],"reason":"Bounded fixture standing responsibility"}));
    w.apply("bind-a", "worker-a", json!({"operation":"bind","commission":"commission","generation":0,"session":"worker-a","reason":"Reconstruct outstanding responsibilities","evidence":[{"reference":"fixture provider enrollment","observation":"The named session is registered."}]}));
    let ask = |body: &str, key: &str| {
        Command::new(env!("CARGO_BIN_EXE_ac"))
            .args(["workspace", "ask", &thread, body])
            .env("AC_WORKSPACE_ENDPOINT", &w.endpoint)
            .env("AC_SESSION_CREDENTIAL", w.credential("worker-a"))
            .env("AC_REPLY_KEY", key)
            .output()
            .unwrap()
    };
    assert!(
        ask("Which boundary should this cover?", "ask-move")
            .status
            .success()
    );
    // A comment moves the thread basis, so the identical retry is different bytes;
    // the landed ask is still confirmed instead of duplicated.
    w.apply(
        "move",
        "commander",
        json!({"operation":"comment","thread":thread,"body":"A later note moves the basis."}),
    );
    assert!(
        ask("Which boundary should this cover?", "ask-move")
            .status
            .success()
    );
    assert_eq!(
        w.show()["questions"].as_array().unwrap().len(),
        1,
        "moved basis does not duplicate"
    );
    // Reusing the key for different text never reports the earlier ask as success.
    let other = ask("A different question under the same key?", "ask-move");
    assert!(
        !other.status.success(),
        "key reuse with new text is refused: {}",
        String::from_utf8_lossy(&other.stderr)
    );
    let state = w.show();
    let questions = state["questions"].as_array().unwrap();
    assert_eq!(questions.len(), 1);
    assert_eq!(
        questions[0]["body"],
        json!("Which boundary should this cover?")
    );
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
