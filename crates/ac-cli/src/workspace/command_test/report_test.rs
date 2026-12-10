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
