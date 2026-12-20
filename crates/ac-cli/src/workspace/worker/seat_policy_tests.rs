use super::*;
use serde_json::json;

#[test]
fn report_commit_reads_only_the_latest_report() {
    let task = json!({
        "id":"t","latest_report":"r2",
        "reports":[{"id":"r1","commit":"1111111111111111111111111111111111111111"},
                   {"id":"r2","commit":"2222222222222222222222222222222222222222"}]
    });
    assert_eq!(
        report_commit(&task),
        Some("2222222222222222222222222222222222222222")
    );
    assert_eq!(
        report_commit(&json!({"id":"t","latest_report":null,"reports":[]})),
        None
    );
}

#[test]
fn selection_rank_prefers_blocked_goals_then_recovery_then_plain_work() {
    assert!(
        crate::workspace::worker::generated::selection_rank(true, false)
            < crate::workspace::worker::generated::selection_rank(false, true)
    );
    assert!(
        crate::workspace::worker::generated::selection_rank(false, true)
            < crate::workspace::worker::generated::selection_rank(false, false)
    );
}
