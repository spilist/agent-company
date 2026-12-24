//! Main's own install decision through the real server: authorship is recorded at write time,
//! survives relief unchanged, and main's question can never displace the commander's.
use super::*;

const INSTALL: &str = "Install 1111111111111111111111111111111111111111";

fn answer(w: &Workspace, key: &str, actor: &str, task: &str, question: &str, body: &str) {
    w.apply(key, actor, json!({"operation":"answer","thread":task,"question":question,"basis":thread(w,task)["basis"],"body":body}));
}

fn main_at_write(w: &Workspace, id: &str) -> Value {
    found(&w.show(), "comments", "id", id)["main_at_write"].clone()
}

#[test]
fn main_install_decision_keeps_write_time_authorship_and_the_commanders_questions() {
    let w = Workspace::new();
    let main = start(&w);
    let (_, task) = create_work(&w, &main);
    let install = |respondent| {
        let mut q = question(&w, &task, respondent);
        q["body"] = json!("Install this change?");
        q["options"] = json!([INSTALL, "Hold"]);
        q["grounds"] = json!("Routine: the change stays inside the reported scope.");
        q
    };
    w.apply("own", "worker-a", install("worker-a"));
    let shown = found(&w.show(), "questions", "id", "own")["rule_changes_html"].to_string();
    assert!(
        shown.contains("No rule comparison for this install"),
        "{shown}"
    );
    answer(&w, "own-answer", "worker-a", &task, "own", INSTALL);
    assert_eq!(main_at_write(&w, "own"), true);
    assert_eq!(main_at_write(&w, "own-answer"), true);
    w.apply(
        "note",
        "commander",
        json!({"operation":"comment","thread":task,"body":"Commander note"}),
    );
    assert_eq!(main_at_write(&w, "note"), Value::Null);

    // After relief the former main's answer is not recorded as main's; the earlier one still is.
    w.apply("late", "worker-a", install("worker-a"));
    w.apply("bind-b", "worker-b", binding(1, "worker-b"));
    answer(&w, "late-answer", "worker-a", &task, "late", INSTALL);
    assert_eq!(main_at_write(&w, "late-answer"), Value::Null);
    assert_eq!(main_at_write(&w, "own-answer"), true);

    // An open commander question, and an answered hold, stay in place.
    w.apply("to-commander", "worker-b", install("commander"));
    let displace = |key, supersedes: Option<&str>| {
        let mut q = install("worker-b");
        q["supersedes"] = json!(supersedes);
        let output = w.command(key, "worker-b", q).output().unwrap();
        let error = String::from_utf8_lossy(&output.stderr);
        assert!(
            !output.status.success()
                && error.contains("Only a question for the commander can replace"),
            "{error}"
        );
    };
    displace("displace-open", Some("to-commander"));
    answer(&w, "hold", "commander", &task, "to-commander", "Hold");
    displace("displace-hold", Some("to-commander"));
    // A fresh question of main's own after a settled one is allowed.
    w.apply("fresh", "worker-b", install("worker-b"));
    // A withdrawal by main is recorded as main's, which decision_for reads as unsettled.
    let mut pause = install("commander");
    pause["supersedes"] = json!("fresh");
    w.apply("pause", "worker-b", pause);
    w.apply(
        "withdraw-pause",
        "worker-b",
        json!({"operation":"withdraw_question","thread":task,"question":"pause","reason":"Fixture"}),
    );
    let view = w.show();
    let held = found(&view, "questions", "id", "to-commander");
    assert_eq!(held["answer"], "hold");
    assert!(held["superseded_by"].is_null());
    let pause = found(&view, "questions", "id", "pause");
    assert_eq!(pause["withdrawal"]["actor"], "worker-b");
    assert!(pause["answer"].is_null() && pause["superseded_by"].is_null());
    assert_eq!(pause["basis"]["task"], thread(&w, &task)["basis"]["task"]);
    assert!(
        view["comments"]
            .as_array()
            .unwrap()
            .iter()
            .all(|c| c["sequence"].is_i64())
    );
    // A commander install question replaced by an unrelated commander question stays linked, and
    // the successor offers no install choice, so decision_for keeps the original in force.
    w.apply("install-ask", "worker-b", install("commander"));
    let mut unrelated = question(&w, &task, "commander");
    unrelated["body"] = json!("Which day?");
    unrelated["options"] = json!(["Monday", "Tuesday"]);
    unrelated["supersedes"] = json!("install-ask");
    w.apply("unrelated", "worker-b", unrelated);
    let view = w.show();
    let original = found(&view, "questions", "id", "install-ask");
    assert_eq!(original["superseded_by"], "unrelated");
    assert!(original["answer"].is_null());
    assert_eq!(
        found(&view, "questions", "id", "unrelated")["options"],
        json!(["Monday", "Tuesday"])
    );
}
