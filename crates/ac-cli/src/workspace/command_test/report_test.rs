use super::*;

#[test]
fn report_records_full_commit_identity_and_rejects_abbreviations() {
    let w = Workspace::new();
    w.open();
    w.apply(
        "pickup-commit",
        "worker-a",
        json!({"operation":"take","task":"ws-request-task","expected":w.basis()}),
    );
    let report = |commit: &str| json!({"operation":"report","task":"ws-request-task","expected":w.basis(),"sortie":"ws-pickup-commit","summary":"Delivered.","evidence":[{"reference":"test","observation":"Result observed."}],"commit":commit});
    w.reject("short-commit", "worker-a", report("abc123"));
    let commit = "0123456789abcdef0123456789abcdef01234567";
    w.apply("full-commit", "worker-a", report(commit));
    assert_eq!(
        w.show()["journal"]["tasks"][0]["reports"][0]["commit"],
        commit
    );
}

#[test]
fn comment_binds_to_a_report_of_the_same_work_with_its_commit() {
    let w = Workspace::new();
    w.open();
    w.apply(
        "pickup-bind",
        "worker-a",
        json!({"operation":"take","task":"ws-request-task","expected":w.basis()}),
    );
    let commit = "0123456789abcdef0123456789abcdef01234567";
    w.apply(
        "report-bind",
        "worker-a",
        json!({"operation":"report","task":"ws-request-task","expected":w.basis(),"sortie":"ws-pickup-bind","summary":"Delivered.","evidence":[{"reference":"test","observation":"Result observed."}],"commit":commit}),
    );
    // An unbound comment is stored without an anchor.
    w.apply(
        "plain",
        "commander",
        json!({"operation":"comment","thread":"ws-request-task","body":"Not on a report."}),
    );
    // A comment on the report card binds to the report and its recorded commit.
    w.apply(
        "bound",
        "commander",
        json!({"operation":"comment","thread":"ws-request-task","body":"On this report.","report":"ws-report-bind"}),
    );
    let view = w.show();
    let comments = view["comments"].as_array().unwrap();
    let plain = comments.iter().find(|c| c["id"] == "plain").unwrap();
    assert_eq!(plain["report"], serde_json::Value::Null);
    assert_eq!(plain["report_commit"], serde_json::Value::Null);
    let bound = comments.iter().find(|c| c["id"] == "bound").unwrap();
    assert_eq!(bound["report"], "ws-report-bind");
    assert_eq!(bound["report_commit"], commit);
    // A report of another work, an unknown report, and a report on a non-work
    // conversation never bind.
    w.apply(
        "other-open",
        "commander",
        json!({"operation":"open","title":"Other work","body":"Other work.","requirements":"Do other work.","session":"worker-a","consumer":"commander"}),
    );
    let other = w.show()["journal"]["tasks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] != "ws-request-task")
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let basis_of = |id: &str| {
        let v = w.show();
        let t = v["journal"]["tasks"]
            .as_array()
            .unwrap()
            .iter()
            .find(|t| t["id"] == id)
            .unwrap();
        json!({"mission_revision":1,"revision":t["state"]["revision"],"generation":t["state"]["generation"]})
    };
    w.apply(
        "other-take",
        "worker-a",
        json!({"operation":"take","task":other,"expected":basis_of(&other)}),
    );
    w.apply(
        "other-report",
        "worker-a",
        json!({"operation":"report","task":other,"expected":basis_of(&other),"sortie":"ws-other-take","summary":"Other delivered.","evidence":[{"reference":"test","observation":"Other result."}],"commit":commit}),
    );
    // A report without a commit still takes a bound reply; the commit stays null.
    w.apply(
        "third-open",
        "commander",
        json!({"operation":"open","title":"Third work","body":"Third work.","requirements":"Do third work.","session":"worker-a","consumer":"commander"}),
    );
    let third = w.show()["journal"]["tasks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] != "ws-request-task" && t["id"] != other)
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_owned();
    w.apply(
        "third-take",
        "worker-a",
        json!({"operation":"take","task":third,"expected":basis_of(&third)}),
    );
    w.apply(
        "no-commit-report",
        "worker-a",
        json!({"operation":"report","task":third,"expected":basis_of(&third),"sortie":"ws-third-take","summary":"No commit.","evidence":[{"reference":"test","observation":"No commit."}],"commit":null}),
    );
    w.apply(
        "no-commit-bound",
        "commander",
        json!({"operation":"comment","thread":third,"body":"On the no-commit report.","report":"ws-no-commit-report"}),
    );
    let view = w.show();
    let on_waiting = view["comments"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == "no-commit-bound")
        .unwrap()
        .clone();
    assert_eq!(on_waiting["report"], "ws-no-commit-report");
    assert_eq!(on_waiting["report_commit"], serde_json::Value::Null);
    // A goal conversation takes a reply on any of its tasks' reports, never on
    // another goal's.
    let mission = view["journal"]["tasks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == "ws-request-task")
        .unwrap()["mission"]
        .as_str()
        .unwrap()
        .to_owned();
    let goal = w
        .apply(
            "goal-thread",
            "commander",
            json!({"operation":"discuss","target":{"kind":"mission","id":mission},"body":"About the goal.","session":null}),
        )["result"]["thread"]
        .as_str()
        .unwrap()
        .to_owned();
    w.apply(
        "goal-bound",
        "commander",
        json!({"operation":"comment","thread":goal,"body":"On the goal's report.","report":"ws-report-bind"}),
    );
    let view = w.show();
    let on_goal = view["comments"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == "goal-bound")
        .unwrap()
        .clone();
    assert_eq!(on_goal["report"], "ws-report-bind");
    assert_eq!(on_goal["report_commit"], commit);
    w.reject(
        "other-report-on-this-work",
        "commander",
        json!({"operation":"comment","thread":"ws-request-task","body":"Wrong work.","report":"ws-other-report"}),
    );
    w.reject(
        "other-report-on-other-goal",
        "commander",
        json!({"operation":"comment","thread":goal,"body":"Wrong goal.","report":"ws-other-report"}),
    );
    w.reject(
        "missing-report",
        "commander",
        json!({"operation":"comment","thread":"ws-request-task","body":"Missing.","report":"ws-no-such-report"}),
    );
    let main = w
        .apply(
            "main-thread",
            "commander",
            json!({"operation":"discuss","target":{"kind":"main"},"body":"A main conversation.","session":null}),
        )["result"]["thread"]
        .as_str()
        .unwrap()
        .to_owned();
    w.reject(
        "report-on-main",
        "commander",
        json!({"operation":"comment","thread":main,"body":"On main.","report":"ws-report-bind"}),
    );
}

#[test]
fn intake_preserves_original_and_only_assigned_session_can_report_for_commander_review() {
    let w = Workspace::new();
    w.open();
    let view = w.show();
    assert_eq!(
        view["journal"]["missions"][0]["revisions"][0]["original"]["content"][0]["text"],
        "  Original <script>alert(1)</script>\nKeep whitespace.  "
    );
    let take = json!({"operation":"take","task":"ws-request-task","expected":w.basis()});
    w.reject("wrong-worker", "worker-b", take.clone());
    w.reject("unknown-worker", "unknown", take.clone());
    w.apply("pickup", "worker-a", take.clone());
    w.apply("pickup", "worker-a", take);
    assert_eq!(
        w.show()["threads"][0]["status"]["label"],
        "Work · In progress"
    );
    let read = w.show()["comments"][0]["source"]["snapshot"].clone();
    w.apply("seen","worker-a",json!({"operation":"acknowledge","thread":"ws-request-task","comment":"request","digest":read}));
    w.apply("report","worker-a",json!({"operation":"report","task":"ws-request-task","expected":w.basis(),"sortie":"ws-pickup","summary":"Preserved and recovered.","evidence":[{"reference":"workspace:request","observation":"Original bytes match."}]}));
    assert_eq!(
        w.show()["threads"][0]["status"],
        json!({"state":"your_assessment","label":"Your assessment","needs_me":true,"also_needs_me":true})
    );
    let owner = success(
        Command::new(env!("CARGO_BIN_EXE_ac"))
            .args(["workspace", "show"])
            .arg(&w.endpoint)
            .arg(w.credential("worker-a"))
            .output()
            .unwrap(),
    );
    assert_eq!(
        owner["threads"][0]["status"],
        json!({"state":"work","label":"Work · Needs consumer assessment","needs_me":false,"also_needs_me":false})
    );
    let assessment = json!({"operation":"assess","task":"ws-request-task","expected":w.basis(),"report":"ws-report","verdict":"accept","summary":"I recovered the original.","evidence":[{"reference":"workspace:request","observation":"Read the preserved original."}]});
    w.reject("self-accept", "worker-a", assessment.clone());
    w.apply("accept", "commander", assessment);
    assert_eq!(
        w.show()["journal"]["tasks"][0]["state"]["phase"],
        "accepted"
    );
    w.reject(
        "changed-retry",
        "commander",
        json!({"operation":"comment","thread":"missing","body":"Not a real thread"}),
    );
}
