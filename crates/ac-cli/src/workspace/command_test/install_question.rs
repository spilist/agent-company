//! Main's own install decision through the real server: authorship is recorded at write time,
//! survives relief unchanged, and main's question can never displace the commander's.
use super::*;

const INSTALL: &str = "Install 1111111111111111111111111111111111111111";

fn ask(
    w: &Workspace,
    key: &str,
    actor: &str,
    task: &str,
    respondent: &str,
    supersedes: Option<&str>,
) -> std::process::Output {
    let command = json!({"operation":"question","thread":task,"basis":thread(w,task)["basis"],"body":"Install this change?",
        "options":[INSTALL,"Hold"],"respondent":respondent,"affects":[],"supersedes":supersedes,
        "grounds":"Routine: the change stays inside the reported scope."});
    w.command(key, actor, command).output().unwrap()
}

fn answer(w: &Workspace, key: &str, actor: &str, task: &str, question: &str, body: &str) {
    w.apply(key, actor, json!({"operation":"answer","thread":task,"question":question,"basis":thread(w,task)["basis"],"body":body}));
}

fn main_at_write(w: &Workspace, id: &str) -> Value {
    w.show()["comments"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == id)
        .unwrap()["main_at_write"]
        .clone()
}

fn refused(output: std::process::Output) -> String {
    assert!(!output.status.success());
    String::from_utf8_lossy(&output.stderr).into_owned()
}

#[test]
fn main_install_decision_keeps_write_time_authorship_and_the_commanders_questions() {
    let w = Workspace::new();
    let main = start(&w);
    let (_, task) = create_work(&w, &main);
    assert!(
        ask(&w, "own", "worker-a", &task, "worker-a", None)
            .status
            .success()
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
    assert!(
        ask(&w, "late", "worker-a", &task, "worker-a", None)
            .status
            .success()
    );
    w.apply("bind-b", "worker-b", binding(1, "worker-b"));
    answer(&w, "late-answer", "worker-a", &task, "late", INSTALL);
    assert_eq!(main_at_write(&w, "late-answer"), Value::Null);
    assert_eq!(main_at_write(&w, "own-answer"), true);

    // An open commander question, and an answered hold, stay in place.
    assert!(
        ask(&w, "to-commander", "worker-b", &task, "commander", None)
            .status
            .success()
    );
    let open = refused(ask(
        &w,
        "displace-open",
        "worker-b",
        &task,
        "worker-b",
        None,
    ));
    assert!(open.contains("commander"), "{open}");
    answer(&w, "hold", "commander", &task, "to-commander", "Hold");
    let held = refused(ask(
        &w,
        "displace-hold",
        "worker-b",
        &task,
        "worker-b",
        Some("to-commander"),
    ));
    assert!(held.contains("commander"), "{held}");
    // A fresh question of main's own after a settled one is allowed.
    assert!(
        ask(&w, "fresh", "worker-b", &task, "worker-b", None)
            .status
            .success()
    );
    // A withdrawal by main is recorded as main's, which decision_for reads as unsettled.
    assert!(
        ask(&w, "pause", "worker-b", &task, "commander", None)
            .status
            .success()
    );
    w.apply(
        "withdraw-pause",
        "worker-b",
        json!({"operation":"withdraw_question","thread":task,"question":"pause","reason":"Fixture"}),
    );
    let view = w.show();
    let pause = view["questions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|q| q["id"] == "pause")
        .unwrap();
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
    assert!(
        ask(&w, "install-ask", "worker-b", &task, "commander", None)
            .status
            .success()
    );
    w.apply(
        "unrelated",
        "worker-b",
        json!({"operation":"question","thread":task,"basis":thread(&w,&task)["basis"],"body":"Which day?",
            "options":["Monday","Tuesday"],"respondent":"commander","affects":[],"supersedes":"install-ask"}),
    );
    let view = w.show();
    let find = |id: &str| {
        view["questions"]
            .as_array()
            .unwrap()
            .iter()
            .find(|q| q["id"] == id)
            .unwrap()
            .clone()
    };
    assert_eq!(find("install-ask")["superseded_by"], "unrelated");
    assert!(find("install-ask")["answer"].is_null());
    assert_eq!(find("unrelated")["options"], json!(["Monday", "Tuesday"]));
}
