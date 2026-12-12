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

#[test]
fn ask_same_key_with_different_text_is_refused() {
    let w = Workspace::new();
    w.open();
    let thread = w.show()["threads"][0]["id"].as_str().unwrap().to_owned();
    commissioned(&w);
    assert!(
        ask(&w, &thread, "worker-a", Some("k-diff"), &["Text one?"])
            .status
            .success()
    );
    assert!(
        !ask(&w, &thread, "worker-a", Some("k-diff"), &["Text two?"])
            .status
            .success()
    );
    let blank = ask(&w, &thread, "worker-a", Some("k-diff"), &[""]);
    assert!(!blank.status.success());
    assert!(String::from_utf8_lossy(&blank.stderr).contains("already identifies different input"));
    assert_eq!(w.show()["questions"].as_array().unwrap().len(), 1);
}

#[test]
fn ask_deduped_key_after_answer_returns_original() {
    let w = Workspace::new();
    w.open();
    let thread = w.show()["threads"][0]["id"].as_str().unwrap().to_owned();
    commissioned(&w);
    assert!(
        ask(&w, &thread, "worker-a", Some("k1-bound"), &["X?"])
            .status
            .success()
    );
    assert!(
        ask(&w, &thread, "worker-a", Some("k2-bound"), &["X?"])
            .status
            .success()
    );
    fired(&w, &thread, "k1-bound");
    let out = ask(&w, &thread, "worker-a", Some("k2-bound"), &["X?"]);
    assert!(out.status.success());
    assert!(String::from_utf8_lossy(&out.stdout).contains("\"authority\""));
    assert_eq!(w.show()["questions"].as_array().unwrap().len(), 1);
}

#[test]
fn ask_same_key_after_answer_replays_instead_of_differing() {
    let w = Workspace::new();
    w.open();
    let thread = w.show()["threads"][0]["id"].as_str().unwrap().to_owned();
    commissioned(&w);
    assert!(
        ask(
            &w,
            &thread,
            "worker-a",
            Some("k-stale-replay"),
            &["Stale replay?"]
        )
        .status
        .success()
    );
    fired(&w, &thread, "k-stale-replay");
    // The same key with the same text must replay the landed receipt with
    // exit 0, even though the stale question is gone and a fresh ask would
    // pick a different supersedes target.
    let out = ask(
        &w,
        &thread,
        "worker-a",
        Some("k-stale-replay"),
        &["Stale replay?"],
    );
    assert!(
        out.status.success(),
        "same-key retry after answer replays: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(w.show()["questions"].as_array().unwrap().len(), 1);
}

#[test]
fn ask_keyed_retry_with_changed_options_is_refused() {
    let w = Workspace::new();
    w.open();
    let thread = w.show()["threads"][0]["id"].as_str().unwrap().to_owned();
    commissioned(&w);
    assert!(
        ask(&w, &thread, "worker-a", Some("k-opt"), &["Keyed?"])
            .status
            .success()
    );
    fired(&w, &thread, "k-opt");
    let out = ask(
        &w,
        &thread,
        "worker-a",
        Some("k-opt"),
        &["Keyed?", "--option", "Yes"],
    );
    assert!(!out.status.success());
    assert_eq!(w.show()["questions"].as_array().unwrap().len(), 1);
}

#[test]
fn ask_key_reuse_by_another_session_is_refused() {
    let w = Workspace::new();
    w.open();
    let thread = w.show()["threads"][0]["id"].as_str().unwrap().to_owned();
    commissioned(&w);
    w.apply("bind-b", "worker-b", json!({"operation":"bind","commission":"commission","generation":1,"session":"worker-b","reason":"Take over","evidence":[{"reference":"fixture provider enrollment","observation":"The named session is registered."}]}));
    assert!(
        ask(&w, &thread, "worker-b", Some("k-share"), &["Shared?"])
            .status
            .success()
    );
    let out = ask(&w, &thread, "worker-a", Some("k-share"), &["Shared?"]);
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("already identifies different input"));
    assert_eq!(w.show()["questions"].as_array().unwrap().len(), 1);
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
