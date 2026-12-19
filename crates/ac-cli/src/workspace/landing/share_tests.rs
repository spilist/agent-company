use super::*;
use crate::slots::line;
use std::fs;

#[test]
fn a_worker_ref_makes_another_machines_commit_available() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let origin = root.join("origin");
    let author = root.join("author");
    let primary = root.join("primary");
    let git = |repo: &Path, args: &[&str]| line(repo, args).unwrap();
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
    git(&author, &["checkout", "-qb", "main"]);
    fs::write(author.join("main"), "base").unwrap();
    git(&author, &["add", "main"]);
    git(&author, &["commit", "-qm", "base"]);
    git(&author, &["push", "-q", "origin", "main"]);
    git(&author, &["checkout", "-qb", "worker/remote"]);
    fs::write(author.join("remote"), "result").unwrap();
    git(&author, &["add", "remote"]);
    git(&author, &["commit", "-qm", "result"]);
    let commit = git(&author, &["rev-parse", "HEAD"]);
    git(&author, &["push", "-q", "origin", "worker/remote"]);
    fs::create_dir_all(&primary).unwrap();
    git(&primary, &["init", "-q"]);
    git(
        &primary,
        &["remote", "add", "origin", origin.to_str().unwrap()],
    );
    git(
        &primary,
        &[
            "fetch",
            "-q",
            "origin",
            "refs/heads/main:refs/remotes/origin/main",
        ],
    );
    let missing = format!("{commit}^{{commit}}");
    assert!(
        !Command::new("git")
            .current_dir(&primary)
            .args(["cat-file", "-e", &missing])
            .status()
            .unwrap()
            .success()
    );
    ensure_commit(&primary, &commit).unwrap();
    assert!(present(&primary, &commit));
    assert!(ensure_commit(&primary, "HEAD").is_ok());
    assert!(ensure_commit(&primary, &"3".repeat(40)).is_err());
    let mapped = std::collections::BTreeMap::from([("ac".to_string(), primary.clone())]);
    let row = |c: &str| serde_json::json!({"repository":"ac","commit":c});
    assert!(crate::workspace::worker::seat_policy::peer_repository_ready(&row(&commit), &mapped));
    assert!(
        !crate::workspace::worker::seat_policy::peer_repository_ready(
            &row(&"3".repeat(40)),
            &mapped
        )
    );
    assert!(
        crate::workspace::worker::seat_policy::peer_repository_ready(
            &serde_json::json!({"repository":"ac"}),
            &mapped
        )
    );
}
