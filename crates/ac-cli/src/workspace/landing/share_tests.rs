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
    git(&origin, &["init", "-q", "--bare", "-b", "main"]);
    let clone = |to: &Path| {
        let (from, to) = (origin.to_str().unwrap(), to.to_str().unwrap());
        git(root, &["clone", "-q", from, to]);
    };
    clone(&author);
    git(&author, &["config", "user.name", "Worker"]);
    git(
        &author,
        &["config", "user.email", concat!("worker@", "example.test")],
    );
    let push = |branch: &str| {
        git(&author, &["checkout", "-qB", branch]);
        git(&author, &["commit", "-q", "--allow-empty", "-m", branch]);
        git(&author, &["push", "-q", "origin", branch]);
        git(&author, &["rev-parse", "HEAD"])
    };
    push("main");
    clone(&primary);
    let commit = push("worker/remote");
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
}
