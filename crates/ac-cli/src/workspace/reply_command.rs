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
    let other = Workspace::new();
    let runtime = other.directory.path().join("run");
    let routes = runtime.join("agent-company/replies").join(&thread);
    std::fs::create_dir_all(&routes).unwrap();
    let route = |endpoint: &str| {
        let name: String = Sha256::digest(endpoint.as_bytes())
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        routes.join(name)
    };
    let marker = format!("{}\n{}\n", w.endpoint, w.credential("worker-a").display());
    let live = route(&w.endpoint);
    std::fs::write(&live, &marker).unwrap();
    let send = || {
        Command::new(env!("CARGO_BIN_EXE_ac"))
            .args(["workspace", "reply", &thread, "Using the delivered route"])
            .env("XDG_RUNTIME_DIR", &runtime)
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
    // A previous store used this port. Refresh must keep its claim.
    let reused = route(&other.endpoint);
    let foreign = format!("{}\n/other/credentials/worker-a.key\n", other.endpoint);
    std::fs::write(&reused, foreign).unwrap();
    other.open();
    let ambiguous = send();
    assert!(!ambiguous.status.success());
    assert!(String::from_utf8_lossy(&ambiguous.stderr).contains("Ambiguous reply route"));
    std::fs::rename(live, reused).unwrap();
    let mismatched = send();
    assert!(!mismatched.status.success());
    assert!(String::from_utf8_lossy(&mismatched.stderr).contains("Invalid reply route"));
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

fn commissioned(w: &Workspace) {
    let source = w.show()["comments"][0]["source"].clone();
    w.apply("commission", "commander", json!({"operation":"commission","role":"main","sessions":["worker-a","worker-b"],"scope":{"kind":"company"},"capabilities":["create","work","manage","assess","publish"],"source":source,"reason":"Bounded fixture standing responsibility"}));
    w.apply("bind-a", "worker-a", json!({"operation":"bind","commission":"commission","generation":0,"session":"worker-a","reason":"Reconstruct outstanding responsibilities","evidence":[{"reference":"fixture provider enrollment","observation":"The named session is registered."}]}));
}

#[test]
fn ask_command_creates_a_level_zero_decision_in_one_line_like_reply() {
    let w = Workspace::new();
    w.open();
    let thread = w.show()["threads"][0]["id"].as_str().unwrap().to_owned();
    commissioned(&w);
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
    success(send());
    let state = w.show();
    assert_eq!(
        state["questions"].as_array().unwrap().len(),
        1,
        "ask writes one question record: {state}"
    );
    assert_eq!(
        state["decisions"].as_array().unwrap().len(),
        1,
        "the decision is the level-0 decision: {state}"
    );
    assert!(
        state["questions"][0]["options"]
            .as_array()
            .unwrap()
            .is_empty()
    );
}

#[test]
fn ask_with_options_creates_buttons_at_level_zero() {
    let w = Workspace::new();
    w.open();
    let thread = w.show()["threads"][0]["id"].as_str().unwrap().to_owned();
    commissioned(&w);
    let output = Command::new(env!("CARGO_BIN_EXE_ac"))
        .args([
            "workspace",
            "ask",
            &thread,
            "Pick one?",
            "--option",
            "Yes",
            "--option",
            "No",
        ])
        .env("AC_WORKSPACE_ENDPOINT", &w.endpoint)
        .env("AC_SESSION_CREDENTIAL", w.credential("worker-a"))
        .env("AC_REPLY_KEY", "ask-options")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "ask with options: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let state = w.show();
    assert_eq!(
        state["questions"][0]["options"].as_array().unwrap().len(),
        2
    );
    assert_eq!(
        state["decisions"][0]["question"],
        state["questions"][0]["id"]
    );
}

#[test]
fn ask_same_thread_same_text_without_key_creates_one_decision() {
    let w = Workspace::new();
    w.open();
    let thread = w.show()["threads"][0]["id"].as_str().unwrap().to_owned();
    commissioned(&w);
    for _ in 0..2 {
        let out = Command::new(env!("CARGO_BIN_EXE_ac"))
            .args(["workspace", "ask", &thread, "Same text again?"])
            .env("AC_WORKSPACE_ENDPOINT", &w.endpoint)
            .env("AC_SESSION_CREDENTIAL", w.credential("worker-a"))
            .env_remove("AC_REPLY_KEY")
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "ask: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
    let state = w.show();
    assert_eq!(
        state["questions"].as_array().unwrap().len(),
        1,
        "keyless second ask dedupes: {state}"
    );
    assert_eq!(state["decisions"].as_array().unwrap().len(), 1);
    let qid = state["questions"][0]["id"].as_str().unwrap().to_owned();
    let basis = w.show()["threads"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == thread)
        .unwrap()["basis"]
        .clone();
    w.apply("answer1", "commander", json!({"operation":"answer","thread":thread,"question":qid,"basis":basis,"body":"Answer yes","images":null}));
    let out2 = Command::new(env!("CARGO_BIN_EXE_ac"))
        .args(["workspace", "ask", &thread, "Same text again?"])
        .env("AC_WORKSPACE_ENDPOINT", &w.endpoint)
        .env("AC_SESSION_CREDENTIAL", w.credential("worker-a"))
        .env("AC_REPLY_KEY", "ask-after-answer")
        .output()
        .unwrap();
    assert!(out2.status.success());
    assert_eq!(
        w.show()["questions"].as_array().unwrap().len(),
        2,
        "after answer a new decision may be opened"
    );
}

#[test]
fn ask_keyed_retry_after_an_answer_does_not_open_a_second_decision() {
    let w = Workspace::new();
    w.open();
    let thread = w.show()["threads"][0]["id"].as_str().unwrap().to_owned();
    commissioned(&w);
    let send = || {
        Command::new(env!("CARGO_BIN_EXE_ac"))
            .args(["workspace", "ask", &thread, "Keyed ask body?"])
            .env("AC_WORKSPACE_ENDPOINT", &w.endpoint)
            .env("AC_SESSION_CREDENTIAL", w.credential("worker-a"))
            .env("AC_REPLY_KEY", "ask-keyed-1")
            .output()
            .unwrap()
    };
    success(send());
    let state = w.show();
    let qid = state["questions"][0]["id"].as_str().unwrap().to_owned();
    let basis = w.show()["threads"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == thread)
        .unwrap()["basis"]
        .clone();
    w.apply("answer1", "commander", json!({"operation":"answer","thread":thread,"question":qid,"basis":basis,"body":"Answer yes","images":null}));
    success(send());
    let state = w.show();
    assert_eq!(
        state["questions"].as_array().unwrap().len(),
        1,
        "keyed retry after the answer returns the landed question: {state}"
    );
}

#[test]
fn ask_supersedes_replaces_even_with_the_same_text() {
    let w = Workspace::new();
    w.open();
    let thread = w.show()["threads"][0]["id"].as_str().unwrap().to_owned();
    commissioned(&w);
    let basis = w.show()["threads"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == thread)
        .unwrap()["basis"]
        .clone();
    w.apply("q1", "worker-a", json!({"operation":"question","thread":thread,"basis":basis,"body":"First proposal?","options":[],"respondent":"commander","affects":[],"supersedes":null}));
    let basis2 = w.show()["threads"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == thread)
        .unwrap()["basis"]
        .clone();
    w.apply("q2", "worker-a", json!({"operation":"question","thread":thread,"basis":basis2,"body":"First proposal?","options":[],"respondent":"commander","affects":[],"supersedes":"q1"}));
    let state = w.show();
    assert_eq!(state["questions"].as_array().unwrap().len(), 2, "{state}");
    assert_eq!(state["questions"][0]["superseded_by"], "q2", "{state}");
    assert!(
        state["questions"][1]["supersedes"].as_str().unwrap() == "q1",
        "{state}"
    );
}

#[test]
fn ask_without_manage_is_refused_identically_to_a_direct_question() {
    let w = Workspace::new();
    w.open();
    w.apply("register-c","commander", json!({"operation":"register","session":"tester-c","engine":"plain","provider_session":"fixture-tester-c","label":"tester-c"}));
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
fn ask_keyed_retry_after_a_basis_move_returns_the_landed_question() {
    let w = Workspace::new();
    w.open();
    let thread = w.show()["threads"][0]["id"].as_str().unwrap().to_owned();
    commissioned(&w);
    let send = || {
        Command::new(env!("CARGO_BIN_EXE_ac"))
            .args(["workspace", "ask", &thread, "Moved while asking?"])
            .env("AC_WORKSPACE_ENDPOINT", &w.endpoint)
            .env("AC_SESSION_CREDENTIAL", w.credential("worker-a"))
            .env("AC_REPLY_KEY", "ask-keyed-stale")
            .output()
            .unwrap()
    };
    success(send());
    // A comment moves the conversation basis under the landed ask.
    w.apply(
        "noise",
        "worker-a",
        json!({"operation":"comment","thread":thread,"body":"A comment moves the basis"}),
    );
    success(send());
    let state = w.show();
    assert_eq!(
        state["questions"].as_array().unwrap().len(),
        1,
        "a basis-moved keyed retry returns the landed question: {state}"
    );
}

#[path = "ask_keys_test.rs"]
mod ask_keys_test;
