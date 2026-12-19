use super::*;
use std::{fs, path::Path};

fn git(repo: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .current_dir(repo)
        .args(args)
        .output()
        .unwrap();
    assert!(output.status.success(), "{:?}", output);
    String::from_utf8_lossy(&output.stdout).trim().to_owned()
}

#[test]
fn a_reported_commit_must_match_the_existing_worker_branch_tip() {
    let dir = tempfile::tempdir().unwrap();
    let repo = dir.path();
    git(repo, &["init", "-qb", "main"]);
    git(repo, &["config", "user.name", "Worker"]);
    git(
        repo,
        &["config", "user.email", concat!("worker@", "example.test")],
    );
    fs::write(repo.join("f"), "a").unwrap();
    git(repo, &["add", "f"]);
    git(repo, &["commit", "-qm", "a"]);
    git(repo, &["switch", "-qc", "worker/alice"]);
    let tip = git(repo, &["rev-parse", "HEAD"]);
    assert!(check(repo, "alice", &tip).is_ok());
    let typo = format!("{}{}", &tip[..8], "0".repeat(tip.len() - 8));
    assert!(
        check(repo, "alice", &typo).is_err(),
        "prefix-only match is refused"
    );
    // A different branch actor with no branch is not constrained by tests/fixtures.
    assert!(check(repo, "bob", &typo).is_ok());
}
