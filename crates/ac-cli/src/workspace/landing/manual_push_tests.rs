use super::*;

#[test]
fn main_requires_original_push_and_matching_aggregate() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    fake(dir);
    let gh = GitHub {
        repository: REPO,
        executable: &dir.join("gh"),
    };
    let red = dir.join("red");
    let check = || verify(&gh, BASE, None, &red);
    assert!(check().is_ok());
    for (file, pointer, value) in [
        ("main", "/workflow_runs/0/conclusion", json!("cancelled")),
        ("main", "/workflow_runs/0/conclusion", Value::Null),
        ("main", "/workflow_runs/0/run_attempt", Value::Null),
        ("main", "/workflow_runs/0/run_attempt", json!(0)),
        ("original-jobs", "/jobs/0/run_id", json!(7)),
        ("original-jobs", "/jobs/0/run_attempt", Value::Null),
        ("original-jobs", "/jobs/0/run_attempt", json!(2)),
        ("original-jobs", "/jobs/0/head_sha", json!(HEAD)),
        ("original-jobs", "/jobs/0/conclusion", json!("failure")),
    ] {
        let mut data: Value = serde_json::from_slice(&fs::read(dir.join(file)).unwrap()).unwrap();
        *data.pointer_mut(pointer).unwrap() = value;
        store(dir, file, data);
        assert!(check().is_err(), "{pointer}");
        fake(dir);
    }
}

#[test]
fn merged_recovers_original_proof_after_a_green_rerun() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    fake(dir);
    let gh = GitHub {
        repository: REPO,
        executable: &dir.join("gh"),
    };
    let hold = dir.join("hold");
    store(dir, "hold", json!({"pr":7,"head":HEAD,"base":BASE}));
    store(dir, "sent", json!({}));
    let reset = || {
        store(
            dir,
            "main",
            json!({"workflow_runs":[push_run(MERGED, 2, "success")]}),
        );
        store(dir, "push", push_jobs(MERGED, 2));
        original_push(dir, MERGED);
    };
    reset();
    assert_eq!(check_merged(&gh, &hold).unwrap()["merged"], MERGED);
    for (file, pointer, value) in [
        ("original", "/id", json!(7)),
        ("original", "/run_attempt", json!(2)),
        ("original", "/run_attempt", Value::Null),
        ("original", "/head_sha", json!(BASE)),
        ("original", "/head_branch", json!("other")),
        ("original", "/event", json!("pull_request")),
        ("original", "/name", json!("Lean seed")),
        ("original", "/status", json!("in_progress")),
        ("original", "/conclusion", json!("failure")),
        ("original", "/conclusion", json!("cancelled")),
        ("original", "/conclusion", Value::Null),
        ("original-jobs", "/jobs/0/conclusion", json!("failure")),
        ("original-jobs", "/jobs/0/run_attempt", json!(2)),
        ("original-jobs", "/total_count", json!(2)),
        ("push", "/jobs/0/run_id", json!(7)),
        ("push", "/jobs/0/run_attempt", json!(1)),
        ("push", "/jobs/0/conclusion", json!("failure")),
    ] {
        let mut data: Value = serde_json::from_slice(&fs::read(dir.join(file)).unwrap()).unwrap();
        *data.pointer_mut(pointer).unwrap() = value;
        store(dir, file, data);
        assert!(check_merged(&gh, &hold).is_err(), "{file} {pointer}");
        assert!(hold.exists() && !hold.with_extension("red").exists());
        reset();
    }
}

#[test]
fn red_main_survives_a_green_rerun_until_human_clearance() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    fake(dir);
    let gh = GitHub {
        repository: REPO,
        executable: &dir.join("gh"),
    };
    let hold = dir.join("hold");
    store(dir, "hold", json!({"pr":7,"head":HEAD,"base":BASE}));
    store(dir, "sent", json!({}));
    let push = |result: &str, attempt: u64| {
        store(
            dir,
            "main",
            json!({"workflow_runs":[push_run(MERGED, attempt, result)]}),
        )
    };
    let stale = check_merged(&gh, &hold).unwrap_err().to_string();
    assert!(stale.contains(&format!("No matching Verify push run for {MERGED}")));
    assert!(stale.contains(BASE) && !stale.contains("success"));
    store(dir, "main", json!({"workflow_runs":[]}));
    assert!(
        check_merged(&gh, &hold)
            .unwrap_err()
            .to_string()
            .contains("No Verify push run found")
    );
    store(
        dir,
        "main",
        json!({"workflow_runs":[{"event":"push","name":"Verify","head_sha":MERGED,
        "head_branch":"main","status":"in_progress","conclusion":null}]}),
    );
    let waiting = check_merged(&gh, &hold).unwrap_err().to_string();
    assert!(waiting.contains(MERGED) && waiting.contains("in_progress"));
    assert!(hold.exists() && !hold.with_extension("red").exists());
    push("success", 1);
    original_push(dir, MERGED);
    assert_eq!(check_merged(&gh, &hold).unwrap()["merged"], MERGED);
    store(
        dir,
        "commit",
        json!({"sha":MERGED,"tree":{"sha":TREE},"parents":[{"sha":HEAD},{"sha":BASE}]}),
    );
    assert!(
        check_merged(&gh, &hold)
            .unwrap_err()
            .to_string()
            .contains("Merge parents")
    );
    fake(dir);
    fs::remove_file(dir.join("original")).unwrap();
    push("failure", 2);
    assert!(check_merged(&gh, &hold).is_err());
    assert!(hold.exists() && hold.with_extension("red").exists());
    push("success", 3);
    store(dir, "push", push_jobs(MERGED, 3));
    assert!(
        check_merged(&gh, &hold)
            .unwrap_err()
            .to_string()
            .contains("Human clearance")
    );
    fs::remove_file(hold.with_extension("red")).unwrap();
    assert!(check_merged(&gh, &hold).is_err());
    assert!(hold.exists() && !hold.with_extension("red").exists());
    original_push(dir, MERGED);
    assert_eq!(check_merged(&gh, &hold).unwrap()["merged"], MERGED);
}
