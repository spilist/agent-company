use super::receipt_admission::{
    base_repo, fixture_digest, fixture_environment, fixture_scope, mark_verified, open_task,
    report_request,
};
use super::*;
use std::fs;

#[test]
fn a_stale_environment_receipt_stays_out_and_one_repair_comment_asks_for_a_new_report() {
    let mut w = workspace();
    let root = w.directory.path().canonicalize().unwrap();
    let repo = base_repo(&root);
    let git = |args: &[&str]| run(&repo, args);
    git(&["switch", "-qc", "stale", "main"]);
    fs::write(repo.join("stale"), "stale").unwrap();
    git(&["add", "stale"]);
    git(&["commit", "-qm", "stale"]);
    let commit = git(&["rev-parse", "HEAD"]);
    git(&["switch", "-q", "main"]);
    mark_verified(&repo, &commit);
    let task = open_task(&w, "stale");
    let expected = w.basis_for(&task);
    fs::write(
        root.join("repositories.json"),
        json!({"ac":repo}).to_string(),
    )
    .unwrap();
    for file in ["serial-queue", "builtin-landing"] {
        fs::write(root.join(file), "").unwrap();
    }
    w.stop();
    w.start();
    let current = fixture_environment();
    let stale = current.replace("node=26.14.0", "node=26.14.1");
    let mut request = report_request(&task, "stale", &commit, expected);
    request["gate"]["environment"] = json!(stale);
    w.apply("stale-report", "worker-a", request);
    wait(&root, "stale environment refusal", || {
        w.show()["home"]["blocked"]
            .as_array()
            .and_then(|rows| {
                rows.iter()
                    .find(|row| row["task"] == "ws-stale-task" && row["state"] == "queue_blocked")
            })
            .and_then(|row| row["reason"].as_str().map(str::to_owned))
            .is_some_and(|reason| reason.contains("expected environment"))
    });
    wait(&root, "receipt repair comment", || {
        w.show()["comments"].as_array().unwrap().iter().any(|c| {
            c["id"]
                .as_str()
                .is_some_and(|id| id.starts_with("receipt-repair-"))
        })
    });
    let repair_comments = w.show()["comments"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| {
            c["id"]
                .as_str()
                .is_some_and(|id| id.starts_with("receipt-repair-"))
        })
        .count();
    assert_eq!(repair_comments, 1);
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    let queued: bool = db
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM landing_progress WHERE task='ws-stale-task')",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert!(!queued);
}

#[test]
fn an_arbitrary_hex_receipt_format_is_refused_and_not_queued() {
    let mut w = workspace();
    let root = w.directory.path().canonicalize().unwrap();
    let repo = base_repo(&root);
    let git = |args: &[&str]| run(&repo, args);
    git(&["switch", "-qc", "hex", "main"]);
    fs::write(repo.join("hex"), "hex").unwrap();
    git(&["add", "hex"]);
    git(&["commit", "-qm", "hex"]);
    let commit = git(&["rev-parse", "HEAD"]);
    let tree = git(&["rev-parse", &format!("{commit}^{{tree}}")]);
    git(&["switch", "-q", "main"]);
    let dir = repo.join(".git/ac-verify/receipts");
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        dir.join(format!(
            "{tree}-{}",
            fixture_digest(&fixture_environment(), fixture_scope())
        )),
        format!("{tree}\n{}\n123\n", "a".repeat(64)),
    )
    .unwrap();
    let task = open_task(&w, "hex");
    let expected = w.basis_for(&task);
    fs::write(
        root.join("repositories.json"),
        json!({"ac":repo}).to_string(),
    )
    .unwrap();
    for file in ["serial-queue", "builtin-landing"] {
        fs::write(root.join(file), "").unwrap();
    }
    w.stop();
    w.start();
    w.apply(
        "hex-report",
        "worker-a",
        report_request(&task, "hex", &commit, expected),
    );
    wait(&root, "arbitrary hex receipt refusal", || {
        w.show()["home"]["blocked"]
            .as_array()
            .and_then(|rows| {
                rows.iter()
                    .find(|row| row["task"] == "ws-hex-task" && row["state"] == "queue_blocked")
            })
            .and_then(|row| row["reason"].as_str().map(str::to_owned))
            .is_some_and(|reason| reason.contains("expected environment"))
    });
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    let queued: bool = db
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM landing_progress WHERE task='ws-hex-task')",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert!(!queued);
}
