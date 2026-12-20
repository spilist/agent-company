use super::{Overlord, Workspace};
use serde_json::{Value, json};

pub(super) fn check(
    w: &Workspace,
    files: &str,
    stand: &Overlord,
    agent: &impl Fn(&str, Value) -> Value,
    stands: &impl Fn(Vec<Value>, &str),
) {
    const TASK: &str = "ws-request-task";
    // A request saved before a concurrent comment is refused by the server. The same pass
    // recovers with a fresh basis and a new key after that definite rejection.
    let old_basis = w.show()["threads"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == TASK)
        .unwrap()["basis"]
        .clone();
    let old = json!({"key":"stale-trust-request","command":{"operation":"question","thread":TASK,"basis":old_basis,"body":"old question","options":[],"respondent":"commander","affects":[],"supersedes":null}});
    // An interrupted prior temporary write is ignored on recovery and cannot become the request.
    std::fs::write(format!("{files}/.interrupted-trust-temp"), b"{\"key\":").unwrap();
    std::fs::write(format!("{files}/trust-question.json"), old.to_string()).unwrap();
    w.apply(
        "concurrent-comment",
        "commander",
        json!({"operation":"comment","thread":TASK,"body":"Changed while request was pending"}),
    );
    stand.screen("Trust this folder?\nCodex can read, edit, and run files here.");
    stands(
        vec![agent("working", json!({"state_approx":true}))],
        "unseen",
    );
    let asked = w.show()["questions"][0]["id"].clone();
    w.apply(
        "trust-settled",
        super::worker::STARTER,
        json!({"operation":"withdraw_question","thread":TASK,"question":asked,"reason":"Already resolved"}),
    );
    std::fs::remove_file(format!("{files}/trust-question.json")).unwrap();
    w.apply(
        "new-comment",
        "commander",
        json!({"operation":"comment","thread":TASK,"body":"Changed after resolution"}),
    );
    stands(
        vec![agent("working", json!({"state_approx":true}))],
        "unseen",
    );
    let questions = w.show()["questions"].as_array().unwrap().clone();
    assert_eq!(questions[0]["state"], "withdrawn");
    assert_eq!(
        questions.len(),
        1,
        "a repeated pass does not duplicate the alert"
    );
    assert_eq!(questions[0]["respondent"], "commander");
    assert!(
        questions[0]["body"]
            .as_str()
            .unwrap()
            .contains("folder trust dialog")
    );
    stand.screen("");
    stand.set(vec![agent("working", json!({}))]);
}
