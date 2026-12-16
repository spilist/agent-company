use super::builtin_provider_flow;
use std::{fs, path::Path};

/// Mode 2: the fake moved the head after the observation that chose the merge, so only the merge
/// operation's reread sees it; wait for the next observation, which follows that operation's return.
pub(super) fn merge_operation_saw_the_head_move(state: &Path, trace: &Path) {
    let moved = super::poll("head moved in the merge operation", || {
        let state: serde_json::Value = serde_json::from_slice(&fs::read(state).ok()?).ok()?;
        state["moved_at"].as_u64()
    });
    super::poll("observation after the move", || {
        let calls = fs::read_to_string(trace).ok()?;
        let mut after = calls.lines().skip(moved as usize);
        after
            .any(|call| call.contains("\"--branch\""))
            .then_some(())
    });
}

/// Mode 6: the head moved after the last check; one request, bound to the reported head, was
/// refused and followed by a new observation.
pub(super) fn one_refused_request_for_the_reported_head(attempts: &Path, trace: &Path, head: &str) {
    let sent = fs::read_to_string(attempts).unwrap();
    assert!(
        sent.lines().count() == 1 && sent.contains(&format!("\"sha\":\"{head}\"")),
        "one merge request bound to the reported head: {sent}"
    );
    let calls = fs::read_to_string(trace).unwrap();
    assert!(calls[calls.find("/merge").unwrap()..].contains("pulls?state=all"));
}

#[test]
fn builtin_provider_merges_exact_sha_and_installs() {
    builtin_provider_flow(0);
}
#[test]
fn builtin_ci_failure_names_failed_jobs_and_run() {
    builtin_provider_flow(1);
}
#[test]
fn head_moved_after_the_merge_choice_sends_no_merge() {
    builtin_provider_flow(2);
}
#[test]
fn builtin_cancelled_ci_reruns_once_then_merges() {
    builtin_provider_flow(3);
}
#[test]
fn builtin_red_main_freezes_merge_and_shows_on_board() {
    builtin_provider_flow(4);
}
#[test]
fn builtin_conflict_asks_the_owner_to_repair() {
    builtin_provider_flow(5);
}
#[test]
fn head_moved_after_the_last_check_is_refused_and_repaired() {
    builtin_provider_flow(6);
}
#[test]
fn builtin_reviewer_blocker_asks_for_observed_claims() {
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
