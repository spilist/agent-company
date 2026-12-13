use super::builtin_provider_flow;

#[test]
fn builtin_provider_merges_exact_sha_and_installs() {
    builtin_provider_flow(0);
}
#[test]
fn builtin_ci_failure_restarts_and_takes_the_same_reported_work() {
    builtin_provider_flow(1);
}
#[test]
fn changed_head_waits_without_merge() {
    builtin_provider_flow(2);
}
#[test]
fn builtin_cancelled_ci_reruns_once_and_installs() {
    builtin_provider_flow(3);
}
#[test]
fn builtin_red_main_freezes_merge_and_shows_on_board() {
    builtin_provider_flow(4);
}
#[test]
fn builtin_conflict_restarts_the_same_reported_work() {
    builtin_provider_flow(5);
}
#[test]
fn builtin_rejected_merge_restarts_the_same_reported_work() {
    builtin_provider_flow(6);
}
#[test]
fn changed_head_during_merge_waits_without_merge() {
    builtin_provider_flow(7);
}
#[test]
fn builtin_reviewer_blocker_restarts_the_reported_work() {
    builtin_provider_flow(8);
}
#[test]
fn builtin_reviewer_unavailable_waits_without_merge() {
    builtin_provider_flow(9);
}
#[test]
fn builtin_reviewer_invalid_output_waits_without_merge() {
    builtin_provider_flow(10);
}
#[test]
fn builtin_external_blocker_blocks_merge() {
    builtin_provider_flow(11);
}
#[test]
fn builtin_external_missing_waits_without_merge() {
    builtin_provider_flow(12);
}

#[test]
fn landing_decision_preserves_a_commander_question_until_a_real_report_reply() {
    use serde_json::json;
    let w = super::workspace();
    let task = "ws-review-task";
    w.apply("review","commander",json!({"operation":"open","title":"Review","body":"Check","requirements":"Verify","session":"worker-b","consumer":"commander"}));
    w.apply(
        "pick-review",
        "worker-b",
        json!({"operation":"take","task":task,"expected":w.basis_for(task)}),
    );
    w.apply("deliver-review","worker-b",json!({"operation":"report","task":task,"expected":w.basis_for(task),"sortie":"ws-pick-review","summary":"Checked","commit":"a".repeat(40),"evidence":[{"reference":"fixture","observation":"Checked"}]}));
    w.apply(
        "pending-question",
        "commander",
        json!({"operation":"comment","thread":task,"body":"What changed?"}),
    );
    let pending = || {
        w.show()["owed_replies"]
            .as_array()
            .unwrap()
            .iter()
            .any(|c| c["comment"] == "pending-question")
    };
    assert!(pending());
    let mut comment = json!({"operation":"comment","thread":task,"landing_review":true,"report":"ws-deliver-review",
        "body":json!({"verdict":"pass","review":{"reference":"fixture","observation":"Checked"}}).to_string()});
    w.apply("decision", "worker-b", comment.clone());
    assert!(pending());
    comment.as_object_mut().unwrap().remove("landing_review");
    comment["body"] = json!("The report includes the new evidence.");
    w.apply("actual-reply", "worker-b", comment);
    assert!(!pending());
}
