use super::super::check::{Args, now_ms};
use super::super::record::{merge_entries, recovered_marker, render_success};
use super::super::*;
use super::sample;
use crate::storage::digest;
use std::path::Path;

#[test]
fn one_resume_claim_owns_recovery_and_renews_the_deadline() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let mut record = sample();
    record.status = "failed".into();
    record.reason = Some("old failure".into());
    record.result_parts = Some(2);
    record.result_sha256 = Some(digest(b"ok"));
    record.result_bytes = Some(2);
    let base = now_ms() + 10_000;
    ledger::save(root, &record, Some("ok"), 2, 1, base + 100).unwrap();
    let stored = ledger::get(root, &record.id).unwrap().unwrap();
    assert!(ledger::claim_resume(root, &stored, base + 500).unwrap());
    assert!(
        !ledger::claim_resume(root, &stored, base + 600).unwrap(),
        "a second caller with the same observed row must not own recovery"
    );
    let claimed = ledger::get(root, &record.id).unwrap().unwrap();
    assert_eq!(claimed.record.status, "posting");
    assert_eq!(claimed.deadline, base + 500);
    assert!(claimed.updated_at > stored.updated_at);
    let mut succeeded = record.clone();
    succeeded.status = "succeeded".into();
    succeeded.comment = Some(record.id.clone());
    succeeded.verified = true;
    ledger::save(root, &succeeded, Some("ok"), 2, 2, base + 500).unwrap();
    assert!(
        !ledger::claim_resume(root, &stored, base + 900).unwrap(),
        "a delayed retry cannot overwrite the finished recovery"
    );
    let after = ledger::get(root, &record.id).unwrap().unwrap();
    assert_eq!(after.record.status, "succeeded");
    assert_eq!(after.posted, 2);
}

#[test]
fn comment_only_reviewer_merge_shows_failure_and_recovers_only_with_intact_parts() {
    let data = "가".repeat(20000);
    let mut record = sample();
    record.id = "reviewer-x".into();
    let (ready, bodies) = render_success(&record, &data).unwrap();
    assert!(bodies.len() >= 2);
    let success_body = bodies[0].clone();
    let part2 = bodies[1].clone();
    let mut failed = ready.clone();
    failed.status = "failed".into();
    failed.reason = Some("second failed".into());
    let failure_body = super::record::failure_body(&failed, "");
    let recovered_body = format!("{}\nrecovered", recovered_marker(&ready));
    let complete = [
        ("reviewer-x", "ws-task", "worker-a", success_body.as_str()),
        (
            "reviewer-x-fail-1-1",
            "ws-task",
            "worker-a",
            failure_body.as_str(),
        ),
        ("reviewer-x-p2", "ws-task", "worker-a", part2.as_str()),
    ];
    let merged = merge_entries(vec![], &complete, 50);
    assert_eq!(merged.len(), 1);
    assert_eq!(
        merged[0].status, "failed",
        "an intact success body must not clear a later failure without a recovery observation"
    );
    assert!(!merged[0].verified);
    let reversed = [
        (
            "reviewer-x-fail-0-1",
            "ws-task",
            "worker-a",
            failure_body.as_str(),
        ),
        ("reviewer-x", "ws-task", "worker-a", success_body.as_str()),
        ("reviewer-x-p2", "ws-task", "worker-a", part2.as_str()),
    ];
    let merged = merge_entries(vec![], &reversed, 50);
    assert_eq!(
        merged[0].status, "failed",
        "a first result posted after a failure is not a recovery confirmation"
    );
    let recovery_after_failure = [
        (
            "reviewer-x-fail-0-1",
            "ws-task",
            "worker-a",
            failure_body.as_str(),
        ),
        ("reviewer-x", "ws-task", "worker-a", success_body.as_str()),
        ("reviewer-x-p2", "ws-task", "worker-a", part2.as_str()),
        (
            "reviewer-x-recovered-1",
            "ws-task",
            "worker-a",
            recovered_body.as_str(),
        ),
    ];
    let merged = merge_entries(vec![], &recovery_after_failure, 50);
    assert_eq!(merged[0].status, "succeeded");
    let recovered = [
        ("reviewer-x", "ws-task", "worker-a", success_body.as_str()),
        (
            "reviewer-x-fail-1-1",
            "ws-task",
            "worker-a",
            failure_body.as_str(),
        ),
        ("reviewer-x-p2", "ws-task", "worker-a", part2.as_str()),
        (
            "reviewer-x-recovered-1",
            "ws-task",
            "worker-a",
            recovered_body.as_str(),
        ),
    ];
    let merged = merge_entries(vec![], &recovered, 50);
    assert_eq!(merged.len(), 1);
    assert_eq!(merged[0].status, "succeeded");
    assert!(!merged[0].verified);
    assert_eq!(merged[0].comment.as_deref(), Some("reviewer-x"));
    let failed_again = [
        ("reviewer-x", "ws-task", "worker-a", success_body.as_str()),
        (
            "reviewer-x-recovered-1",
            "ws-task",
            "worker-a",
            recovered_body.as_str(),
        ),
        (
            "reviewer-x-fail-replay-2",
            "ws-task",
            "worker-a",
            failure_body.as_str(),
        ),
    ];
    let merged = merge_entries(vec![], &failed_again, 50);
    assert_eq!(
        merged[0].status, "failed",
        "a failure posted after recovery must win by sequence"
    );
    let tampered = part2.replacen("가", "나", 1);
    let wrong = [
        ("reviewer-x", "ws-task", "worker-a", success_body.as_str()),
        (
            "reviewer-x-fail-1-1",
            "ws-task",
            "worker-a",
            failure_body.as_str(),
        ),
        ("reviewer-x-p2", "ws-task", "worker-a", tampered.as_str()),
        (
            "reviewer-x-recovered-1",
            "ws-task",
            "worker-a",
            recovered_body.as_str(),
        ),
    ];
    let merged = merge_entries(vec![], &wrong, 50);
    assert_eq!(merged[0].status, "failed");
    let bad_header = part2.replacen("2/2", "9/9", 1);
    let header = [
        ("reviewer-x", "ws-task", "worker-a", success_body.as_str()),
        (
            "reviewer-x-fail-1-1",
            "ws-task",
            "worker-a",
            failure_body.as_str(),
        ),
        ("reviewer-x-p2", "ws-task", "worker-a", bad_header.as_str()),
        (
            "reviewer-x-recovered-1",
            "ws-task",
            "worker-a",
            recovered_body.as_str(),
        ),
    ];
    let merged = merge_entries(vec![], &header, 50);
    assert_eq!(
        merged[0].status, "failed",
        "a mismatched part header must not clear the failure"
    );
}

#[test]
fn releasing_an_unconfirmed_resume_claim_leaves_a_retryable_row() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let mut record = sample();
    record.status = "posting".into();
    record.result_parts = Some(1);
    record.result_sha256 = Some(digest(b"ok"));
    record.result_bytes = Some(2);
    ledger::save(root, &record, Some("ok"), 1, 0, 50).unwrap();
    let stored = ledger::get(root, &record.id).unwrap().unwrap();
    let args = Args {
        store: root.to_path_buf(),
        endpoint: "http://127.0.0.1:1".into(),
        key: Path::new("/tmp/unused-reviewer-key").to_path_buf(),
        thread: "ws-task".into(),
        prompt: Path::new("/tmp/unused-reviewer-prompt").to_path_buf(),
        agent: None,
        tree: Path::new("/tmp").to_path_buf(),
        seconds: 900,
        id: Some(record.id.clone()),
        subject: record.subject.clone().unwrap_or_default(),
    };
    let error = super::release_unconfirmed(
        &args,
        &stored.record,
        "ok",
        1,
        0,
        stored.deadline,
        "읽지 못해 확인하지 못함".into(),
    )
    .unwrap_err();
    assert!(error.to_string().contains("확인하지 못함"));
    let after = ledger::get(root, &record.id).unwrap().unwrap();
    assert_eq!(after.record.status, "failed");
    assert_eq!(after.result.as_deref(), Some("ok"));
    assert_eq!(after.posted, 0);
    assert!(ledger::claim_resume(root, &after, now_ms() + 10_000).unwrap());
}
