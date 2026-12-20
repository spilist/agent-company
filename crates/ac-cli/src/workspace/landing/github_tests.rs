use super::*;
use std::fs;

fn executable(dir: &Path) -> std::path::PathBuf {
    let path = dir.join("gh-response");
    std::os::unix::fs::symlink(crate::process_support::fixture_binary(), &path).unwrap();
    path
}

#[test]
fn sha_ci_ignores_other_heads_and_uses_latest_run_for_each_workflow() {
    let dir = tempfile::tempdir().unwrap();
    let binary = executable(dir.path());
    let runs = dir.path().join("out");
    let gh = GitHub {
        repository: "o/r",
        executable: &binary,
    };
    let head = "1".repeat(40);
    let other = "2".repeat(40);
    let mut rows = json!([
        {"headSha":head,"databaseId":1,"workflowDatabaseId":9,"status":"completed","conclusion":"success"},
        {"headSha":other,"databaseId":4,"workflowDatabaseId":9,"status":"completed","conclusion":"failure"},
        {"headSha":head,"databaseId":3,"workflowDatabaseId":9,"status":"queued","conclusion":null}
    ]);
    fs::write(&runs, rows.to_string()).unwrap();
    assert_eq!(gh.workflow_ci(&head).unwrap().as_deref(), Some("pending"));
    rows[2]["status"] = json!("completed");
    rows[2]["conclusion"] = json!("cancelled");
    fs::write(&runs, rows.to_string()).unwrap();
    assert_eq!(gh.workflow_ci(&head).unwrap().as_deref(), Some("cancelled"));
    rows[2]["conclusion"] = json!("success");
    fs::write(&runs, rows.to_string()).unwrap();
    assert_eq!(gh.workflow_ci(&head).unwrap().as_deref(), Some("success"));
    assert_eq!(
        gh.workflow_ci(&"3".repeat(40)).unwrap().as_deref(),
        Some("pending")
    );
}

#[test]
fn rerun_targets_failed_jobs_on_the_same_run() {
    let dir = tempfile::tempdir().unwrap();
    let binary = executable(dir.path());
    let args = dir.path().join("args");
    fs::write(dir.path().join("out"), "").unwrap();
    let gh = GitHub {
        repository: "o/r",
        executable: &binary,
    };
    gh.rerun("123").unwrap();
    let recorded = fs::read_to_string(&args).unwrap();
    assert!(recorded.contains("rerun") && recorded.contains("--failed"));
    assert!(
        recorded.contains("--repo") && recorded.contains("o/r"),
        "{recorded}"
    );
    assert!(gh.rerun("nope").is_err());
}

#[test]
fn merge_rejections_are_distinct_from_uncertain_outcomes() {
    let dir = tempfile::tempdir().unwrap();
    let binary = executable(dir.path());
    let gh = GitHub {
        repository: "o/r",
        executable: &binary,
    };
    let error = dir.path().join("err");
    for status in [405, 409, 422] {
        fs::write(&error, format!("rejected (HTTP {status})")).unwrap();
        assert!(gh.merge_head(1, &"1".repeat(40)).unwrap().is_none());
    }
    fs::write(&error, "network timeout").unwrap();
    assert!(gh.merge_head(1, &"1".repeat(40)).is_err());
    fs::remove_file(error).unwrap();
    fs::write(
        dir.path().join("out"),
        json!({"merged":true,"sha":"2".repeat(40)}).to_string(),
    )
    .unwrap();
    assert_eq!(
        gh.merge_head(1, &"1".repeat(40)).unwrap(),
        Some("2".repeat(40))
    );
}
