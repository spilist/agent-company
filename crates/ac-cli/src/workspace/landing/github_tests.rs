use super::*;
use std::{fs, os::unix::fs::PermissionsExt};

#[test]
fn sha_ci_ignores_other_heads_and_uses_latest_run_for_each_workflow() {
    let dir = tempfile::tempdir().unwrap();
    let binary = dir.path().join("gh");
    let runs = dir.path().join("runs.json");
    fs::write(&binary, format!("#!/bin/sh\ncat '{}'\n", runs.display())).unwrap();
    fs::set_permissions(&binary, fs::Permissions::from_mode(0o700)).unwrap();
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
    assert_eq!(gh.workflow_ci(&head).unwrap().as_deref(), Some("failure"));
    rows[2]["conclusion"] = json!("success");
    fs::write(&runs, rows.to_string()).unwrap();
    assert_eq!(gh.workflow_ci(&head).unwrap().as_deref(), Some("success"));
    assert_eq!(
        gh.workflow_ci(&"3".repeat(40)).unwrap().as_deref(),
        Some("pending")
    );
}

#[test]
fn update_rejection_is_distinguished_from_unknown_transport_failure() {
    let dir = tempfile::tempdir().unwrap();
    let binary = dir.path().join("gh");
    fs::write(
        &binary,
        "#!/bin/sh\ncat >/dev/null\necho 'rejected (HTTP 422)' >&2\nexit 1\n",
    )
    .unwrap();
    fs::set_permissions(&binary, fs::Permissions::from_mode(0o700)).unwrap();
    let gh = GitHub {
        repository: "o/r",
        executable: &binary,
    };
    assert!(!gh.update_branch(1, &"1".repeat(40)).unwrap());
    fs::write(
        &binary,
        "#!/bin/sh\ncat >/dev/null\necho 'network timeout' >&2\nexit 1\n",
    )
    .unwrap();
    assert!(gh.update_branch(1, &"1".repeat(40)).is_err());
}

#[test]
fn merge_rejections_are_distinct_from_uncertain_outcomes() {
    let dir = tempfile::tempdir().unwrap();
    let binary = dir.path().join("gh");
    let gh = GitHub {
        repository: "o/r",
        executable: &binary,
    };
    for status in [405, 409, 422] {
        fs::write(
            &binary,
            format!("#!/bin/sh\ncat >/dev/null\necho 'rejected (HTTP {status})' >&2\nexit 1\n"),
        )
        .unwrap();
        fs::set_permissions(&binary, fs::Permissions::from_mode(0o700)).unwrap();
        assert!(gh.merge_head(1, &"1".repeat(40)).unwrap().is_none());
    }
    fs::write(
        &binary,
        "#!/bin/sh\ncat >/dev/null\necho 'network timeout' >&2\nexit 1\n",
    )
    .unwrap();
    assert!(gh.merge_head(1, &"1".repeat(40)).is_err());
    fs::write(
        &binary,
        format!(
            "#!/bin/sh\ncat >/dev/null\nprintf '%s' '{{\"merged\":true,\"sha\":\"{}\"}}'\n",
            "2".repeat(40)
        ),
    )
    .unwrap();
    assert_eq!(
        gh.merge_head(1, &"1".repeat(40)).unwrap(),
        Some("2".repeat(40))
    );
}
