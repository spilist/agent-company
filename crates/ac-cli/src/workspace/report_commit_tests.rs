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
    assert!(check(repo, "alice", "t", &tip).is_ok());
    let typo = format!("{}{}", &tip[..8], "0".repeat(tip.len() - 8));
    assert!(
        check(repo, "alice", "t", &typo).is_err(),
        "prefix-only match is refused"
    );
    assert!(check(repo, "alice", "t", "HEAD").is_err());
    assert!(check(repo, "alice", "t", &tip[..8]).is_err());
    assert!(check(repo, "bob", "t", &typo).is_err());
    assert!(check(repo, "bob", "t", &tip).is_err());
    // Once a task has its own branch, the session-wide tip no longer speaks for it.
    git(repo, &["switch", "-qc", "worker/alice@t"]);
    fs::write(repo.join("f"), "b").unwrap();
    git(repo, &["commit", "-qam", "b"]);
    let own = git(repo, &["rev-parse", "HEAD"]);
    assert!(check(repo, "alice", "t", &own).is_ok());
    let refused = check(repo, "alice", "t", &tip).unwrap_err().to_string();
    assert!(refused.contains("worker/alice@t tip"), "{refused}");
    assert!(check(repo, "alice", "u", &tip).is_ok());
    let refused = check(repo, "alice", "u", &own).unwrap_err().to_string();
    assert!(refused.contains("worker/alice tip"), "{refused}");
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
    check(&primary, "alice", "t", &tip).unwrap();
    let typo = format!("{}{}", &tip[..8], "0".repeat(tip.len() - 8));
    assert!(check(&primary, "alice", "t", &typo).is_err());
}

#[test]
fn every_admitted_session_and_task_pair_names_a_distinct_branch_git_accepts() {
    let long = "t".repeat(128);
    let pairs = [
        ("cron-host", "ws-main-0b96-cron-branch-1"),
        ("cron-host", "ws-main-0b96-cron-branch-2"),
        ("cron", "host-ws-main-0b96-cron-branch-1"),
        ("cron-host", "fix..retry"),
        ("cron-host", "fix.lock"),
        ("cron-host", "trailing."),
        ("cron-host", "ws-Fix-task"),
        ("cron-host", "ws-fix-task"),
        ("Cron-Host", "ws-fix-task"),
        (".hidden", "task"),
        ("s".repeat(128).leak(), long.as_str()),
        ("s".repeat(128).leak(), "u".repeat(128).leak()),
    ];
    let mut seen = std::collections::BTreeSet::new();
    for (actor, task) in pairs {
        let branch = handoff_branch(actor, task);
        let status = Command::new("git")
            .args(["check-ref-format", "--branch", &branch])
            .output()
            .unwrap();
        assert!(status.status.success(), "{actor} {task}: {branch}");
        assert!(branch.rsplit('/').next().unwrap().len() <= 200, "{branch}");
        assert!(
            seen.insert(branch.to_ascii_lowercase()),
            "{branch} is shared, ignoring case"
        );
    }
    assert_eq!(
        handoff_branch("cron-host", "ws-main-0b96-cron-branch-1"),
        "worker/cron-host@ws-main-0b96-cron-branch-1"
    );
    let at_limit = "t".repeat(200 - "a@".len());
    assert_eq!(
        handoff_branch("a", &at_limit),
        format!("worker/a@{at_limit}")
    );
    let past_limit = format!("{at_limit}t");
    assert!(handoff_branch("a", &past_limit).starts_with("worker/ac-handoff-"));
}
