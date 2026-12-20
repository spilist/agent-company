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
    assert!(check(repo, "alice", None, &tip).is_ok());
    let typo = format!("{}{}", &tip[..8], "0".repeat(tip.len() - 8));
    assert!(
        check(repo, "alice", None, &typo).is_err(),
        "prefix-only match is refused"
    );
    assert!(check(repo, "alice", None, "HEAD").is_err());
    assert!(check(repo, "alice", None, &tip[..8]).is_err());
    assert!(check(repo, "bob", None, &typo).is_err());
    assert!(check(repo, "bob", None, &tip).is_err());
}

#[test]
fn a_pushed_origin_worker_branch_is_fetched_and_must_match_the_commit() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let origin = root.join("origin");
    let author = root.join("author");
    let primary = root.join("primary");
    fs::create_dir_all(&origin).unwrap();
    git(&origin, &["init", "-q", "--bare"]);
    git(
        root,
        &[
            "clone",
            "-q",
            origin.to_str().unwrap(),
            author.to_str().unwrap(),
        ],
    );
    git(&author, &["config", "user.name", "Worker"]);
    git(
        &author,
        &["config", "user.email", concat!("worker@", "example.test")],
    );
    git(&author, &["checkout", "-qb", "worker/alice"]);
    fs::write(author.join("f"), "a").unwrap();
    git(&author, &["add", "f"]);
    git(&author, &["commit", "-qm", "a"]);
    let tip = git(&author, &["rev-parse", "HEAD"]);
    git(&author, &["push", "-q", "origin", "worker/alice"]);
    fs::create_dir_all(&primary).unwrap();
    git(&primary, &["init", "-q"]);
    git(
        &primary,
        &["remote", "add", "origin", origin.to_str().unwrap()],
    );
    check(&primary, "alice", None, &tip).unwrap();
    let typo = format!("{}{}", &tip[..8], "0".repeat(tip.len() - 8));
    assert!(check(&primary, "alice", None, &typo).is_err());
}

#[test]
fn a_task_suffixed_worker_branch_also_carries_the_report_commit() {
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
    git(repo, &["switch", "-qc", "worker/cron-t1"]);
    let tip = git(repo, &["rev-parse", "HEAD"]);
    assert!(check(repo, "cron", Some("t1"), &tip).is_ok());
    assert!(check(repo, "cron", Some("t2"), &tip).is_err());
    assert!(check(repo, "cron", None, &tip).is_err());
}
