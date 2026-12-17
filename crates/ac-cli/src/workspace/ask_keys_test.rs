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

/// What the generated key rule cannot see, at the real boundary: the CLI reads the basis and the
/// stale question again on each retry, the server takes the actor from the credential and finds
/// the key before it validates the text, a key whose ask joined an open question keeps that
/// receipt, and every refusal reaches the caller.
#[test]
fn a_keyed_ask_retry_replays_only_the_same_decision_from_the_same_session() {
    let w = Workspace::new();
    w.open();
    let thread = w.show()["threads"][0]["id"].as_str().unwrap().to_owned();
    commissioned(&w);
    let asked = |who, key, body| {
        let out = ask(&w, &thread, who, Some(key), &[body]);
        let error = String::from_utf8_lossy(&out.stderr).into_owned();
        let state = w.show();
        let ids: Vec<&str> = state["questions"]
            .as_array()
            .unwrap()
            .iter()
            .map(|q| q["id"].as_str().unwrap())
            .collect();
        (
            out.status.success(),
            String::from_utf8_lossy(&out.stdout).into_owned(),
            error,
            ids.join(" "),
        )
    };
    let replayed = |key, body, ids: &str| {
        let (ok, out, error, now) = asked("worker-a", key, body);
        assert!(ok && now == ids, "{key} {body}: {error} {now}");
        (out, error)
    };
    let refused = |who, key, body, ids: &str| {
        let (ok, _, error, now) = asked(who, key, body);
        assert!(!ok && now == ids, "{who} {key} {body}: {now}");
        assert!(
            error.contains("already identifies different input"),
            "{error}"
        );
        assert!(!error.contains("AC_REPLY_KEY"), "{error}");
    };
    replayed("k-first", "Proceed?", "k-first");
    replayed("k-alias", "Proceed?", "k-first");
    fired(&w, &thread, "k-first");
    replayed("k-first", "Proceed?", "k-first");
    assert!(
        replayed("k-alias", "Proceed?", "k-first")
            .0
            .contains("\"authority\"")
    );
    refused("worker-a", "k-first", "Something else?", "k-first");
    refused("worker-a", "k-first", "", "k-first");
    replayed("k-next", "Next?", "k-first k-next");
    let expected = w.show()["threads"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == thread)
        .unwrap()["basis"]["task"]["expected"]
        .clone();
    w.apply("revise", "commander", json!({"operation":"revise","task":"ws-request-task","expected":expected,"title":"Changed outcome","requirements":"New criteria","consumer":"commander","reason":"Intent clarified"}));
    let (_, stale) = replayed("k-next", "Next?", "k-first k-next");
    assert!(stale.contains("is stale"), "{stale}");
    refused("worker-b", "k-first", "Proceed?", "k-first k-next");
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
