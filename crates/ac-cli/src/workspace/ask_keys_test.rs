use super::commissioned;
use super::*;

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

fn fired(w: &Workspace, thread: &str, qid: &str) {
    let basis = w.show()["threads"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == thread)
        .unwrap()["basis"]
        .clone();
    w.apply("answer1", "commander", json!({"operation":"answer","thread":thread,"question":qid,"basis":basis,"body":"Answer yes","images":null}));
}

/// Each key prints its own original receipt after an answer or a revision. The server checks
/// the authenticated actor, text and options before validating a new question, and the CLI
/// reports why a changed request was refused.
#[test]
fn a_keyed_ask_retry_replays_only_the_same_decision_from_the_same_session() {
    let w = Workspace::new();
    w.open();
    let thread = w.show()["threads"][0]["id"].as_str().unwrap().to_owned();
    commissioned(&w);
    let asked = |who, key, args: &[&str], ids: &str| {
        let out = ask(&w, &thread, who, Some(key), args);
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
    // The question advances the basis. Reusing it under an alias leaves the basis unchanged.
    refused("worker-b", "k-first", &["Proceed?"], "k-first");
    let alias = replayed("k-alias", "Proceed?", "k-first").0;
    assert_eq!(alias["key"], "k-alias");
    refused("worker-b", "k-alias", &["Proceed?"], "k-first");
    fired(&w, &thread, "k-first");
    assert_eq!(replayed("k-first", "Proceed?", "k-first").0, first);
    let retry = replayed("k-alias", "Proceed?", "k-first").0;
    assert!(retry.get("authority").is_some(), "{retry}");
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
    let expected = w.show()["threads"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == thread)
        .unwrap()["basis"]["task"]["expected"]
        .clone();
    w.apply("revise", "commander", json!({"operation":"revise","task":"ws-request-task","expected":expected,"title":"Changed outcome","requirements":"New criteria","consumer":"commander","reason":"Intent clarified"}));
    let (retry, stale) = replayed("k-next", "Next?", "k-first k-next");
    assert_eq!(retry, next);
    assert!(stale.contains("is stale"), "{stale}");
}

#[test]
fn ask_validation_errors_carry_no_retry_hint() {
    let w = Workspace::new();
    w.open();
    let thread = w.show()["threads"][0]["id"].as_str().unwrap().to_owned();
    commissioned(&w);
    for args in [
        vec![""],
        vec!["Q?", "--option", " "],
        vec![
            "Q?", "--option", "1", "--option", "2", "--option", "3", "--option", "4", "--option",
            "5", "--option", "6", "--option", "7", "--option", "8", "--option", "9",
        ],
    ] {
        let out = ask(&w, &thread, "worker-a", None, &args);
        assert!(!out.status.success());
        assert!(!String::from_utf8_lossy(&out.stderr).contains("AC_REPLY_KEY"));
    }
    let out = ask(&w, "no-such-thread", "worker-a", None, &["Q?"]);
    assert!(!out.status.success());
    assert!(!String::from_utf8_lossy(&out.stderr).contains("AC_REPLY_KEY"));
    let out = ask(&w, &thread, "worker-a", None, &["Q?", "--option"]);
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("--option requires a value"));
    assert!(w.show()["questions"].as_array().unwrap().is_empty());
}

#[test]
fn ask_validates_subject_and_replaces_only_when_it_changes() {
    let w = Workspace::new();
    w.open();
    commissioned(&w);
    let thread = "ws-request-task";
    let send = |key, args: &[&str]| {
        ask(&w, thread, "worker-a", Some(key), args)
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
    assert_eq!(questions[1]["about"], json!({"kind":"thread","id":thread}));
}
