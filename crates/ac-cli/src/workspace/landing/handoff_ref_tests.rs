use super::*;

fn git(repo: &std::path::Path, args: &[&str]) -> String {
    let output = std::process::Command::new("git")
        .current_dir(repo)
        .args(args)
        .output()
        .unwrap();
    assert!(output.status.success(), "{args:?}: {output:?}");
    String::from_utf8_lossy(&output.stdout).trim().to_owned()
}

fn commit_on(repo: &std::path::Path, branch: &str, name: &str) -> String {
    git(repo, &["switch", "-qc", branch, "main"]);
    std::fs::write(repo.join(name), name).unwrap();
    git(repo, &["add", name]);
    git(
        repo,
        &[
            "-c",
            "user.name=Worker",
            "-c",
            concat!("user.email=worker@", "example.test"),
            "commit",
            "-qm",
            name,
        ],
    );
    git(repo, &["push", "-q", "origin", branch]);
    git(repo, &["rev-parse", "HEAD"])
}

#[test]
fn the_handoff_names_the_reporters_task_ref_not_a_session_ref_holding_another_task() {
    let dir = tempfile::tempdir().unwrap();
    let origin = dir.path().join("origin");
    let author = dir.path().join("author");
    let next = dir.path().join("next");
    std::fs::create_dir_all(&origin).unwrap();
    git(&origin, &["init", "-q", "--bare", "-b", "main"]);
    git(
        dir.path(),
        &[
            "clone",
            "-q",
            origin.to_str().unwrap(),
            author.to_str().unwrap(),
        ],
    );
    git(
        &author,
        &[
            "-c",
            "user.name=Worker",
            "-c",
            concat!("user.email=worker@", "example.test"),
            "commit",
            "-q",
            "--allow-empty",
            "-m",
            "base",
        ],
    );
    git(&author, &["push", "-q", "origin", "main"]);
    let checkpoint = commit_on(&author, &format!("worker/worker-a@{TASK}"), "checkpoint");
    let other = commit_on(&author, "worker/worker-a", "another-task");
    assert_ne!(checkpoint, other);

    let f = Fixture::reporting("main", &checkpoint);
    f.request_repair(310);
    assert!(f.sweep(NEVER).is_empty());
    assert_eq!(f.phase(), "ready");
    let summary = task(&f.db)["assessments"]
        .as_array()
        .unwrap()
        .last()
        .unwrap()["summary"]
        .as_str()
        .unwrap()
        .to_owned();
    assert!(
        summary.contains(&format!("체크포인트 커밋 {checkpoint}")),
        "{summary}"
    );
    assert!(
        summary.contains(&format!("git fetch origin {checkpoint}")),
        "{summary}"
    );
    assert!(!summary.contains("`worker/worker-a`"), "{summary}");
    assert!(!summary.contains(&other), "{summary}");
    let named: Vec<&str> = summary
        .split('`')
        .skip(1)
        .step_by(2)
        .filter(|quoted| quoted.starts_with("worker/"))
        .collect();
    assert_eq!(named, [format!("worker/worker-a@{TASK}")], "{summary}");

    git(
        dir.path(),
        &[
            "clone",
            "-q",
            origin.to_str().unwrap(),
            next.to_str().unwrap(),
        ],
    );
    git(&next, &["fetch", "-q", "origin", named[0]]);
    assert_eq!(git(&next, &["rev-parse", "FETCH_HEAD"]), checkpoint);
    git(&next, &["fetch", "-q", "origin", "worker/worker-a"]);
    assert_eq!(
        git(&next, &["rev-parse", "FETCH_HEAD"]),
        other,
        "the session ref holds another task's commit"
    );
}
