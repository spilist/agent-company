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

const THREAD: &str = "ws-request-task";

fn commissioned() -> Workspace {
    let w = Workspace::new();
    w.open();
    let source = w.show()["comments"][0]["source"].clone();
    w.apply("commission", "commander", json!({"operation":"commission","role":"main","sessions":["worker-a","worker-b"],"scope":{"kind":"company"},"capabilities":["create","work","manage","assess","publish"],"source":source,"reason":"Bounded fixture standing responsibility"}));
    w.apply("bind-a", "worker-a", json!({"operation":"bind","commission":"commission","generation":0,"session":"worker-a","reason":"Reconstruct outstanding responsibilities","evidence":[{"reference":"fixture provider enrollment","observation":"The named session is registered."}]}));
    w
}

fn ask(
    w: &Workspace,
    thread: &str,
    who: &str,
    key: Option<&str>,
    args: &[&str],
) -> std::process::Output {
    let mut c = Command::new(env!("CARGO_BIN_EXE_ac"));
    c.args(["workspace", "ask", thread])
        .args(args)
        .env("AC_WORKSPACE_ENDPOINT", &w.endpoint)
        .env("AC_SESSION_CREDENTIAL", w.credential(who));
    match key {
        Some(k) => c.env("AC_REPLY_KEY", k),
        None => c.env_remove("AC_REPLY_KEY"),
    };
    c.output().unwrap()
}

#[track_caller]
fn conflict(out: std::process::Output) {
    let error = String::from_utf8_lossy(&out.stderr);
    assert!(
        !out.status.success() && error.contains("already identifies different input"),
        "{out:?}"
    );
}

fn answer(w: &Workspace, question: &Value) {
    w.apply(
        "answer1",
        "commander",
        json!({"operation":"answer", "thread":THREAD,
        "question":question["id"], "basis":question["response_basis"], "body":"Answer yes"}),
    );
}

fn correct(w: &Workspace, question: &Value, index: usize) -> Value {
    w.apply(
        "correction",
        "worker-a",
        json!({
            "operation":"question", "thread":THREAD, "basis":question["response_basis"],
            "body":question["body"], "options":[], "respondent":"commander",
            "affects":[], "supersedes":question["id"]
        }),
    );
    let board = w.show();
    let rows = board["questions"].as_array().unwrap();
    assert_eq!(rows.len(), index + 2);
    assert_eq!(rows[index]["id"], question["id"]);
    assert_eq!(rows[index]["superseded_by"], "correction");
    assert_eq!(rows[index + 1]["supersedes"], question["id"]);
    decision(&board, "correction");
    board
}

/// Each key prints its own original receipt after an answer or a revision. The server checks
/// the authenticated actor, text and options before validating a new question, and the CLI
/// reports why a changed request was refused.
#[test]
fn a_keyed_ask_retry_replays_only_the_same_decision_from_the_same_session() {
    let w = commissioned();
    let asked = |who, key, args: &[&str], ids: &[&str]| {
        let out = ask(&w, THREAD, who, Some(key), args);
        let state = w.show();
        let now: Vec<&str> = state["questions"]
            .as_array()
            .unwrap()
            .iter()
            .map(|q| q["id"].as_str().unwrap())
            .collect();
        assert_eq!(now, ids, "{who} {key} {args:?}");
        (out, state)
    };
    let accepted = |key, body, ids: &[&str]| {
        let (out, board) = asked("worker-a", key, &[body], ids);
        let error = String::from_utf8_lossy(&out.stderr).into_owned();
        (success(out), error, board)
    };
    let issued = |key, body, ids: &[&str]| {
        let receipt = accepted(key, body, ids).0;
        assert_eq!(receipt["key"], key);
        assert_eq!(receipt["result"]["id"], *ids.last().unwrap());
        assert_eq!(
            receipt["authority"],
            json!({"kind":"commission","id":"commission","generation":1})
        );
        receipt
    };
    let one = &["k-first"];
    let refused = |who, key, args: &[&str]| conflict(asked(who, key, args, one).0);
    let first = issued("k-first", "Proceed?", one);
    let (retry, _, board) = accepted("k-first", "Proceed?", one);
    assert_eq!(retry, first);
    assert_eq!(board["questions"][0]["options"], json!([]));
    decision(&board, "k-first");
    // The question advances the basis. Reusing it under an alias leaves the basis unchanged.
    refused("worker-b", "k-first", &["Proceed?"]);
    let alias = issued("k-alias", "Proceed?", one);
    refused("worker-b", "k-alias", &["Proceed?"]);
    answer(&w, &first["result"]);
    assert_eq!(accepted("k-first", "Proceed?", one).0, first);
    assert_eq!(accepted("k-alias", "Proceed?", one).0, alias);
    refused("worker-a", "k-first", &["Something else?"]);
    refused("worker-a", "k-first", &["Proceed?", "--option", "Yes"]);
    refused("worker-a", "k-first", &[""]);
    let both = &["k-first", "k-next"];
    let next = issued("k-next", "Next?", both);
    let expected = &next["result"]["response_basis"]["task"]["expected"];
    w.apply("revise", "commander", json!({"operation":"revise","task":THREAD,"expected":expected,"title":"Changed outcome","requirements":"New criteria","consumer":"commander","reason":"Intent clarified"}));
    let (retry, stale, _) = accepted("k-next", "Next?", both);
    assert_eq!(retry, next);
    assert!(stale.contains("is stale"), "{stale}");
}

#[test]
fn validation_errors_give_no_retry_hint_and_leave_the_first_ask_correctable() {
    let w = commissioned();
    let invalid = |thread, args: &[&str]| {
        let out = ask(&w, thread, "worker-a", None, args);
        let error = String::from_utf8_lossy(&out.stderr);
        assert!(!out.status.success(), "{out:?}");
        assert!(!error.contains("AC_REPLY_KEY"), "{error}");
        error.into_owned()
    };
    invalid(THREAD, &[""]);
    invalid(THREAD, &["Q?", "--option", " "]);
    invalid(
        THREAD,
        &[
            "Q?", "--option", "1", "--option", "2", "--option", "3", "--option", "4", "--option",
            "5", "--option", "6", "--option", "7", "--option", "8", "--option", "9",
        ],
    );
    invalid("no-such-thread", &["Q?"]);
    assert!(invalid(THREAD, &["Q?", "--option"]).contains("--option requires a value"));
    assert!(w.show()["questions"].as_array().unwrap().is_empty());
    let first = success(ask(&w, THREAD, "worker-a", Some("plain"), &["Proceed?"]));
    correct(&w, &first["result"], 0);
}

#[test]
fn ask_validates_subject_and_replaces_only_when_it_changes() {
    let w = commissioned();
    let send = |key, args: &[&str]| ask(&w, THREAD, "worker-a", Some(key), args);
    for (key, subject) in [
        ("unknown", "thread:absent"),
        ("unpublished", "wiki:absent"),
        ("invalid", "other:absent"),
    ] {
        let out = send(key, &["Proceed?", "--about", subject]);
        assert!(!out.status.success());
    }
    success(send("plain", &["Proceed?"]));
    let args = ["Proceed?", "--about", "thread:ws-request-task"];
    let unnamed = send("unnamed", &args);
    assert!(!unnamed.status.success());
    let err = String::from_utf8_lossy(&unnamed.stderr);
    assert!(err.contains("plain") && err.contains("supersedes"), "{err}");
    success(send(
        "related",
        &[&args[..], &["--supersedes", "plain"]].concat(),
    ));
    success(send("again", &args));
    let state = w.show();
    let questions = state["questions"].as_array().unwrap();
    assert_eq!(questions.len(), 2);
    assert_eq!(questions[1]["supersedes"], "plain");
    assert_eq!(questions[1]["about"], json!({"kind":"thread","id":THREAD}));
}

fn decision(board: &Value, id: &str) {
    let active = board["decisions"].as_array().unwrap();
    assert_eq!(active.len(), 1, "{active:?}");
    assert_eq!(active[0]["question"], id);
}

#[test]
fn keyless_asks_share_one_live_question_and_reopen_before_explicit_correction() {
    let w = commissioned();
    let send = || success(ask(&w, THREAD, "worker-a", None, &["Same text again?"]));
    let first = send();
    let id = first["key"].as_str().unwrap();
    let next = send();
    assert_ne!(next["key"].as_str().unwrap(), id);
    assert_eq!(next["result"]["id"], id);
    let board = w.show();
    assert_eq!(board["questions"].as_array().unwrap().len(), 1);
    decision(&board, id);
    answer(&w, &first["result"]);

    let fresh = send();
    let opened = fresh["key"].as_str().unwrap();
    assert_ne!(opened, id);
    let board = w.show();
    let rows = board["questions"].as_array().unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0]["answer"], "answer1");
    assert!(rows[0]["superseded_by"].is_null() && rows[1]["supersedes"].is_null());
    assert_eq!(rows[1]["id"], opened);
    decision(&board, opened);
    let corrected = correct(&w, &fresh["result"], 1);
    assert_eq!(corrected["questions"][0]["answer"], "answer1");
}

#[test]
fn option_order_changes_the_decision() {
    let w = commissioned();
    let send = |key, first, second| {
        let args = ["Pick one?", "--option", first, "--option", second];
        ask(&w, THREAD, "worker-a", Some(key), &args)
    };
    let first = success(send("q1", "Yes", "No"));
    let board = w.show();
    decision(&board, "q1");
    let original = json!(["Yes", "No"]);
    assert_eq!(first["result"]["options"], original);
    assert_eq!(board["questions"][0]["options"], original);

    conflict(send("q1", "No", "Yes"));
    let args = [
        "Pick one?",
        "--option",
        "No",
        "--option",
        "Yes",
        "--supersedes",
        "q1",
    ];
    let second = success(ask(&w, THREAD, "worker-a", Some("q2"), &args));
    let board = w.show();
    let rows = board["questions"].as_array().unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0]["options"], original);
    let reversed = json!(["No", "Yes"]);
    assert_eq!(second["result"]["options"], reversed);
    assert_eq!(rows[1]["options"], reversed);
    assert_eq!(rows[1]["supersedes"], "q1");
    decision(&board, "q2");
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
    let denied = ask(
        &w,
        &thread,
        "tester-c",
        Some("ask-c"),
        &["Which boundary should this cover?"],
    );
    assert!(!denied.status.success(), "ask inherits the question guards");
    assert!(w.show()["questions"].as_array().unwrap().is_empty());
}
