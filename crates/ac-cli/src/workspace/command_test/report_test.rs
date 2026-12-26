use super::*;

#[path = "report_gate_test.rs"]
mod report_gate_test;

#[path = "report_handoff_test.rs"]
mod report_handoff_test;

#[test]
fn comment_binds_to_a_report_of_the_same_work_with_its_commit() {
    let w = Workspace::new();
    w.open();
    let commit = "0123456789abcdef0123456789abcdef01234567";
    let deliver = |name: &str, commit: Option<&str>| {
        if name != "request" {
            w.apply(name, "commander", json!({"operation":"open","title":name,"body":"Work.","requirements":"Do the work.","session":"worker-a","consumer":"commander"}));
        }
        let task = format!("ws-{name}-task");
        w.apply(
            &format!("{name}-take"),
            "worker-a",
            json!({"operation":"take","task":task,"expected":w.basis_for(&task)}),
        );
        w.apply(
            &format!("{name}-report"),
            "worker-a",
            json!({"operation":"report","task":task,"expected":w.basis_for(&task),"sortie":format!("ws-{name}-take"),"summary":"Delivered.","evidence":[{"reference":"test","observation":"Result observed."}],"commit":commit}),
        );
        task
    };
    let task = deliver("request", Some(commit));
    let other = deliver("other", Some(commit));
    let third = deliver("third", None);
    let mission = w.show()["journal"]["tasks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == task)
        .unwrap()["mission"]
        .clone();
    let discuss = |key: &str, target: Value| {
        let opened = w.apply(
            key,
            "commander",
            json!({"operation":"discuss","target":target,"body":"About it.","session":null}),
        );
        opened["result"]["thread"].as_str().unwrap().to_owned()
    };
    let goal = discuss("goal-thread", json!({"kind":"mission","id":mission}));
    let main = discuss("main-thread", json!({"kind":"main"}));
    let on = |thread: &str, report: Option<&str>| json!({"operation":"comment","thread":thread,"body":"A comment.","report":report});
    for (key, thread, report, bound) in [
        ("plain", &task, None, None),
        ("bound", &task, Some("ws-request-report"), Some(commit)),
        ("no-commit", &third, Some("ws-third-report"), None),
        ("goal-bound", &goal, Some("ws-request-report"), Some(commit)),
    ] {
        w.apply(key, "commander", on(thread, report));
        let view = w.show();
        let mut comments = view["comments"].as_array().unwrap().iter();
        let comment = comments.find(|c| c["id"] == key).unwrap();
        assert_eq!(comment["report"], json!(report), "{key}");
        assert_eq!(comment["report_commit"], json!(bound), "{key}");
    }
    for (key, thread, report) in [
        ("other-report-on-this-work", &task, "ws-other-report"),
        ("other-report-on-other-goal", &goal, "ws-other-report"),
        ("missing-report", &task, "ws-no-such-report"),
        ("report-on-main", &main, "ws-request-report"),
        ("goal-report-on-other-work", &other, "ws-request-report"),
    ] {
        w.reject(key, "commander", on(thread, Some(report)));
    }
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
    w.unchanged(|| {
        let refused = w
            .command("unknown-worker", "unknown", take.clone())
            .output()
            .unwrap();
        assert_eq!(refused.status.code(), Some(2));
    });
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
    let mut assessment = json!({"operation":"assess","task":"ws-request-task","expected":w.basis(),"report":"ws-report","verdict":"accept","summary":"I recovered the original.","evidence":[{"reference":"workspace:request","observation":"Read the preserved original."}]});
    w.reject("generic-accept", "commander", assessment.clone());
    assessment["evidence"][0]["observation"] =
        "Counterexample:  \nRuled out by comparing bytes.".into();
    w.reject("blank-counterexample", "commander", assessment.clone());
    assessment["evidence"][0]["observation"] =
        "Counterexample: <wrong outcome>\nRuled out by <observed result>".into();
    w.reject("copied-template", "commander", assessment.clone());
    assessment["evidence"][0]["observation"] = "Counterexample: Whitespace lost.\nRuled out by comparing the original bytes after restart.".into();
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

#[test]
fn rejected_verdict_reaches_next_taker_in_result_and_thread() {
    let w = Workspace::new();
    w.open();
    let first = w.apply(
        "first-take",
        "worker-a",
        json!({"operation":"take","task":"ws-request-task","expected":w.basis()}),
    );
    let sortie1 = first["result"]["key"].as_str().unwrap().to_owned();
    let basis1 = w.basis();
    w.apply("first-report", "worker-a", json!({"operation":"report","gate":{"status":"pass","observation":"cargo xtask verify passed"},"task":"ws-request-task","expected":basis1,"sortie":sortie1,"summary":"First try.","evidence":[{"reference":"fixture","observation":"First."}]}));
    let basis_after_report = w.basis();
    let report_id = "ws-first-report";
    w.apply("reject", "commander", json!({"operation":"assess","task":"ws-request-task","expected":basis_after_report,"report":report_id,"verdict":"reject","summary":"Still needs the verdict comment.","evidence":[{"reference":"consumer:check","observation":"Rejected because X missing."}]}));
    let generation = w.show()["threads"][0]["generation"].as_u64().unwrap();
    w.apply("unroute", "commander", json!({"operation":"assign","thread":"ws-request-task","generation":generation,"expected":w.basis(),"session":null,"reason":"Free for next taker after reject"}));
    w.apply("route", "commander", json!({"operation":"assign","thread":"ws-request-task","generation":generation + 1,"expected":w.basis(),"session":"worker-b","reason":"Assign only"}));
    let assigned = w.show()["comments"].to_string();
    assert!(!assigned.contains("-verdict"), "{assigned}");
    let basis_ready = w.basis();
    let second = w.apply(
        "second-take",
        "worker-b",
        json!({"operation":"take","task":"ws-request-task","expected":basis_ready}),
    );
    let verdict = &second["result"]["verdict"];
    assert!(!verdict.is_null());
    assert_eq!(verdict["verdict"], "reject");
    assert_eq!(verdict["summary"], "Still needs the verdict comment.");
    assert_eq!(verdict["report"], report_id);
    assert!(!verdict["requirements"].as_str().unwrap().trim().is_empty());
    assert_eq!(verdict["older_revision"], false);
    let view = w.show();
    let comments = view["comments"].as_array().unwrap();
    let delivered = comments
        .iter()
        .find(|c| c["id"] == "ws-second-take-verdict" && c["thread"] == "ws-request-task")
        .expect("verdict comment");
    let body = delivered["body"].as_str().unwrap();
    assert!(body.contains("Still needs the verdict comment."));
    assert!(body.contains("reject from ws-first-report"));
    assert!(body.contains("Rejected by commander"));
    let count = view["comments"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| c["id"] == "ws-second-take-verdict")
        .count();
    assert_eq!(count, 1);
    let replay = w.apply(
        "second-take",
        "worker-b",
        json!({"operation":"take","task":"ws-request-task","expected":basis_ready}),
    );
    assert_eq!(replay["result"]["key"], second["result"]["key"]);
    assert_eq!(
        w.show()["comments"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|c| c["id"] == "ws-second-take-verdict")
            .count(),
        1
    );
    w.apply("change","commander",json!({"operation":"revise","task":"ws-request-task","expected":w.basis(),"title":"Changed","requirements":"Changed","consumer":"commander","reason":"New text"}));
    assert_eq!(w.show()["goals"][0]["work"][0]["title"], "Changed");
    w.apply("stop","commander",json!({"operation":"cancel","task":"ws-request-task","expected":w.basis(),"reason":"Stop work"}));
    let comments = w.show()["comments"].to_string();
    assert!(!comments.contains("ws-stop-verdict"));
}

#[path = "queue_pass.rs"]
mod queue_pass;
