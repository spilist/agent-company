use super::{run, wait, workspace};
use crate::upgrade_test::{fixture_link, installer};
use serde_json::json;
use std::{fs, path::Path};

pub(super) fn setup(root: &Path, repo: &Path) {
    let bin = root.join("builtin-bin");
    fs::create_dir_all(repo.join("tools")).unwrap();
    fs::create_dir(repo.join("web")).unwrap();
    fs::write(repo.join("web/playwright.config.ts"), "").unwrap();
    fs::write(repo.join("web/package.json"), "{}").unwrap();
    fs::create_dir(&bin).unwrap();
    for file in [
        "builtin-bin/git",
        "builtin-bin/arrival",
        "builtin-bin/gh",
        "builtin-bin/cargo",
        "builtin-bin/npm",
        "builtin-bin/node",
        "fake-systemd-run",
        "unit-status",
    ] {
        fixture_link(&root.join(file));
    }
    let git = |args: &[&str]| run(repo, args);
    git(&["init", "-qb", "main"]);
    git(&["config", "user.name", "Fixture"]);
    git(&["config", "user.email", concat!("fixture@", "example.test")]);
    git(&["init", "--bare", "-q", ".git/origin"]);
    git(&["remote", "add", "origin", ".git/origin"]);
    installer(repo);
    fs::write(repo.join("tools/public-exceptions.txt"), "").unwrap();
    git(&["add", "."]);
    git(&["commit", "-qm", "base"]);
    git(&["push", "origin", "main"]);
}

#[test]
fn blocker_on_combined_tree_returns_before_any_publication() {
    let mut w = workspace();
    let root = w.directory.path().canonicalize().unwrap();
    let repo = root.join("builtin-checkout");
    setup(&root, &repo);
    let git = |args: &[&str]| run(&repo, args);
    git(&["switch", "-qc", "worker"]);
    fs::write(repo.join("reject-arrival"), "retry").unwrap();
    git(&["add", "."]);
    git(&["commit", "-qm", "worker"]);
    let commit = git(&["rev-parse", "HEAD"]);
    git(&["switch", "-q", "main"]);
    fs::write(repo.join("caller"), "new caller").unwrap();
    git(&["add", "."]);
    git(&["commit", "-qm", "caller"]);
    git(&["push", "origin", "main"]);
    git(&["update-ref", "-d", "refs/remotes/origin/main"]);
    let task = "ws-request-task";
    w.apply(
        "take",
        "worker-a",
        json!({"operation":"take","task":task,"expected":w.basis_for(task)}),
    );
    w.apply("arrival-report","worker-a",json!({"operation":"report","task":task,"expected":w.basis_for(task),
        "sortie":"ws-take","summary":"Land the change","commit":commit,"gate":{"status":"pass","observation":"passed"},
        "evidence":[{"reference":"ac:queue","observation":"routine"}]}));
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
    wait(&root, "arrival blocker returned", || {
        w.show()["comments"].as_array().unwrap().iter().any(|c| {
            c["thread"] == task
                && c["body"]
                    .as_str()
                    .is_some_and(|s| s.contains("retry loses the marker") && s.contains("1 of 2"))
        })
    });
    assert!(git(&["ls-remote", "--heads", "origin", "ac-report-*"]).is_empty());
    assert!(!root.join("created").exists());
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    let attempts: i64 = db
        .query_row(
            "SELECT attempts FROM landing_progress WHERE task=?1 AND status='retry'",
            [task],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(attempts, 0);
    w.stop();
    w.start();
    assert_eq!(
        db.query_row(
            "SELECT rounds FROM landing_review_rounds WHERE task=?1",
            [task],
            |r| r.get::<_, i64>(0)
        )
        .unwrap(),
        1
    );
    assert_eq!(
        w.show()["comments"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|c| c["id"].as_str().is_some_and(|id| id.starts_with("repair-")))
            .count(),
        1
    );
}
