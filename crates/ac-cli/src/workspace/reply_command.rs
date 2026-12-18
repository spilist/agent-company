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
        Some(k) => {
            c.env("AC_REPLY_KEY", k);
        }
        None => {
            c.env_remove("AC_REPLY_KEY");
        }
    }
    c.output().unwrap()
}

fn answer(w: &Workspace, qid: &str) {
    w.apply(
        "answer1",
        "commander",
        json!({"operation":"answer", "thread":THREAD,
        "question":qid, "basis":delegation::basis(w, THREAD), "body":"Answer yes","images":null}),
    );
}

/// Each key prints its own original receipt after an answer or a revision. The server checks
/// the authenticated actor, text and options before validating a new question, and the CLI
/// reports why a changed request was refused.
#[test]
fn a_keyed_ask_retry_replays_only_the_same_decision_from_the_same_session() {
    let w = commissioned();
    let asked = |who, key, args: &[&str], ids: &str| {
        let out = ask(&w, THREAD, who, Some(key), args);
        let state = w.show();
        let now: Vec<&str> = state["questions"]
            .as_array()
            .unwrap()
            .iter()
            .map(|q| q["id"].as_str().unwrap())
            .collect();
        assert_eq!(now.join(" "), ids, "{who} {key} {args:?}");
        out
    };
    let replayed = |key, body, ids: &str| {
        let out = asked("worker-a", key, &[body], ids);
        let error = String::from_utf8_lossy(&out.stderr).into_owned();
        (success(out), error)
    };
    let refused = |who, key, args: &[&str], ids: &str| {
        let out = asked(who, key, args, ids);
        assert!(!out.status.success(), "{who} {key} {args:?}");
        let error = String::from_utf8_lossy(&out.stderr);
        assert!(
            error.contains("already identifies different input"),
            "{error}"
        );
    };
    let first = replayed("k-first", "Proceed?", "k-first").0;
    assert_eq!(replayed("k-first", "Proceed?", "k-first").0, first);
    let board = w.show();
    assert_eq!(board["questions"][0]["options"], json!([]));
    decision(&board, "k-first");
    // The question advances the basis. Reusing it under an alias leaves the basis unchanged.
    refused("worker-b", "k-first", &["Proceed?"], "k-first");
    let alias = replayed("k-alias", "Proceed?", "k-first").0;
    assert_eq!(alias["key"], "k-alias");
    assert_eq!(alias["result"]["id"], "k-first");
    assert_eq!(
        alias["authority"],
        json!({"kind":"commission","id":"commission","generation":1})
    );
    refused("worker-b", "k-alias", &["Proceed?"], "k-first");
    answer(&w, "k-first");
    assert_eq!(replayed("k-first", "Proceed?", "k-first").0, first);
    let retry = replayed("k-alias", "Proceed?", "k-first").0;
    assert_eq!(retry, alias);
    refused("worker-a", "k-first", &["Something else?"], "k-first");
    refused(
        "worker-a",
        "k-first",
        &["Proceed?", "--option", "Yes"],
        "k-first",
    );
    refused("worker-a", "k-first", &[""], "k-first");
    let next = replayed("k-next", "Next?", "k-first k-next").0;
    let expected = w.basis_for(THREAD);
    w.apply("revise", "commander", json!({"operation":"revise","task":"ws-request-task","expected":expected,"title":"Changed outcome","requirements":"New criteria","consumer":"commander","reason":"Intent clarified"}));
    let (retry, stale) = replayed("k-next", "Next?", "k-first k-next");
    assert_eq!(retry, next);
    assert!(stale.contains("is stale"), "{stale}");
}

#[test]
fn ask_validation_errors_carry_no_retry_hint() {
    let w = commissioned();
    for args in [
        vec![""],
        vec!["Q?", "--option", " "],
        vec![
            "Q?", "--option", "1", "--option", "2", "--option", "3", "--option", "4", "--option",
            "5", "--option", "6", "--option", "7", "--option", "8", "--option", "9",
        ],
    ] {
        let out = ask(&w, THREAD, "worker-a", None, &args);
        assert!(!out.status.success());
        assert!(!String::from_utf8_lossy(&out.stderr).contains("AC_REPLY_KEY"));
    }
    let out = ask(&w, "no-such-thread", "worker-a", None, &["Q?"]);
    assert!(!out.status.success());
    assert!(!String::from_utf8_lossy(&out.stderr).contains("AC_REPLY_KEY"));
    let out = ask(&w, THREAD, "worker-a", None, &["Q?", "--option"]);
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("--option requires a value"));
    assert!(w.show()["questions"].as_array().unwrap().is_empty());
}

#[test]
fn ask_validates_subject_and_replaces_only_when_it_changes() {
    let w = commissioned();
    let send = |key, args: &[&str]| {
        ask(&w, THREAD, "worker-a", Some(key), args)
            .status
            .success()
    };
    for (key, subject) in [
        ("unknown", "thread:absent"),
        ("unpublished", "wiki:absent"),
        ("invalid", "other:absent"),
    ] {
        assert!(!send(key, &["Proceed?", "--about", subject]));
    }
    assert!(send("plain", &["Proceed?"]));
    let args = ["Proceed?", "--about", "thread:ws-request-task"];
    assert!(send("related", &args));
    assert!(send("again", &args));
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
    answer(&w, id);

    let fresh = send();
    let opened = fresh["key"].as_str().unwrap();
    assert_ne!(opened, id);
    let board = w.show();
    let rows = board["questions"].as_array().unwrap();
    assert_eq!(rows.len(), 2);
    assert!(rows[0]["superseded_by"].is_null() && rows[1]["supersedes"].is_null());
    assert_eq!(rows[1]["id"], opened);
    decision(&board, opened);
    w.apply(
        "q3",
        "worker-a",
        json!({
            "operation":"question", "thread":THREAD, "basis":delegation::basis(&w, THREAD),
            "body":"Same text again?", "options":[], "respondent":"commander",
            "affects":[], "supersedes":opened
        }),
    );
    let board = w.show();
    let rows = board["questions"].as_array().unwrap();
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[1]["superseded_by"], "q3");
    assert_eq!(rows[2]["supersedes"], opened);
    decision(&board, "q3");
}

#[test]
fn option_order_changes_the_decision() {
    let w = commissioned();
    let send = |key, first, second| {
        ask(
            &w,
            THREAD,
            "worker-a",
            Some(key),
            &["Pick one?", "--option", first, "--option", second],
        )
    };
    success(send("q1", "Yes", "No"));
    let board = w.show();
    decision(&board, "q1");
    assert_eq!(board["questions"][0]["options"], json!(["Yes", "No"]));
    let conflict = send("q1", "No", "Yes");
    assert!(!conflict.status.success());
    assert!(
        String::from_utf8_lossy(&conflict.stderr).contains("already identifies different input")
    );
    success(send("q2", "No", "Yes"));
    let board = w.show();
    let rows = board["questions"].as_array().unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0]["options"], json!(["Yes", "No"]));
    assert_eq!(rows[1]["options"], json!(["No", "Yes"]));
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
