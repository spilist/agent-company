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

/// Observe the supervisor's verdict with the other review already passed.
pub(super) fn review_holds(w: &super::Workspace, attempts: &Path, cause: &str, other: &str) {
    super::poll(cause, || {
        assert!(
            !attempts.try_exists().unwrap(),
            "merge requested while waiting for {cause}: {:?}",
            fs::read_to_string(attempts)
        );
        let view = w.show();
        let mut held = false;
        for c in view["comments"].as_array()? {
            if c["thread"] != "ws-request-task" {
                continue;
            }
            let body = c["body"].as_str().unwrap_or_default();
            assert!(
                !c["id"].as_str().unwrap().starts_with("repair-"),
                "unexpected repair: {body}"
            );
            held |= body.contains("독립 검토 (unknown)")
                && body.contains(cause)
                && body.contains(other)
                && !body.contains("PR이 아직 없음");
        }
        held.then_some(())
    });
    // The first merge step commits a fence alongside the comment before sending a request.
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    let (status, fenced): (String, bool) = db
        .query_row(
            "SELECT status, EXISTS(SELECT 1 FROM landing_install_fence WHERE task=?1)
             FROM landing_progress WHERE task=?1 AND report=?2",
            ["ws-request-task", "ws-builtin-report"],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .unwrap();
    assert_eq!((status.as_str(), fenced), ("active", false), "{cause}");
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
fn builtin_reviewer_failure_and_invalid_output_hold_the_same_report() {
    builtin_provider_flow(9);
}
#[test]
fn builtin_reviewer_invalid_output_waits_without_merge() {
    // Invalid output before a PR exists or before main answers can poison the cache.
    builtin_provider_flow(10);
}
#[test]
fn builtin_external_missing_waits_then_blocker_requests_repair() {
    builtin_provider_flow(11);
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
    comment["in_reply_to"] = json!("pending-question");
    comment["reply_digest"] = w.show()["owed_replies"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["comment"] == "pending-question")
        .unwrap()["digest"]
        .clone();
    w.apply("actual-reply", "worker-b", comment);
    assert!(!pending());
}
