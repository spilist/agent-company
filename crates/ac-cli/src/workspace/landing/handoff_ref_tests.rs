use super::*;
use std::path::{Path, PathBuf};

fn git(repo: &Path, args: &[&str]) -> String {
    let output = std::process::Command::new("git")
        .current_dir(repo)
        .args(args)
        .output()
        .unwrap();
    assert!(output.status.success(), "{args:?}: {output:?}");
    String::from_utf8_lossy(&output.stdout).trim().to_owned()
}

fn commit(repo: &Path, name: &str) -> String {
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
    git(repo, &["rev-parse", "HEAD"])
}

/// An origin with `main`, an author clone that pushes, and the supervisor's own checkout.
struct Remote {
    dir: tempfile::TempDir,
    origin: PathBuf,
    author: PathBuf,
    primary: PathBuf,
}

impl Remote {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let origin = dir.path().join("origin");
        std::fs::create_dir_all(&origin).unwrap();
        git(&origin, &["init", "-q", "--bare", "-b", "main"]);
        let clone = |name: &str| {
            let path = dir.path().join(name);
            git(
                dir.path(),
                &[
                    "clone",
                    "-q",
                    origin.to_str().unwrap(),
                    path.to_str().unwrap(),
                ],
            );
            path
        };
        let author = clone("author");
        commit(&author, "base");
        git(&author, &["push", "-q", "origin", "main"]);
        let primary = clone("primary");
        Self {
            dir,
            origin,
            author,
            primary,
        }
    }

    /// Commits on a fresh branch from main and pushes it unless `push` is false.
    fn on(&self, repo: &Path, branch: &str, name: &str, push: bool) -> String {
        git(repo, &["switch", "-qc", branch, "main"]);
        let sha = commit(repo, name);
        if push {
            git(repo, &["push", "-q", "origin", branch]);
        }
        sha
    }

    /// What a member on another machine gets for `reference`, or None when the fetch fails.
    fn fetch_fresh(&self, reference: &str) -> Option<String> {
        let next = self.dir.path().join("next");
        if !next.exists() {
            git(
                self.dir.path(),
                &[
                    "clone",
                    "-q",
                    self.origin.to_str().unwrap(),
                    next.to_str().unwrap(),
                ],
            );
        }
        let fetched = std::process::Command::new("git")
            .current_dir(&next)
            .args(["fetch", "-q", "origin", reference])
            .stderr(std::process::Stdio::null())
            .status()
            .unwrap()
            .success();
        fetched.then(|| git(&next, &["rev-parse", "FETCH_HEAD"]))
    }
}

fn handed(f: &Fixture, checkout: &Path) -> String {
    f.request_repair(310);
    assert!(f.sweep_in(checkout).is_empty());
    assert_eq!(f.phase(), "ready");
    task(&f.db)["assessments"]
        .as_array()
        .unwrap()
        .last()
        .unwrap()["summary"]
        .as_str()
        .unwrap()
        .to_owned()
}

/// Every mention of the reporter's refs is the per-task ref, never the shared session ref.
fn never_the_session_ref(summary: &str) {
    for (at, _) in summary.match_indices("worker/worker-a") {
        assert!(
            summary[at + "worker/worker-a".len()..].starts_with(&format!("@{TASK}")),
            "{summary}"
        );
    }
}

#[test]
fn the_handoff_names_the_task_ref_only_when_origin_holds_the_checkpoint_there() {
    let r = Remote::new();
    let task_ref = format!("worker/worker-a@{TASK}");
    let checkpoint = r.on(&r.author, &task_ref, "checkpoint", true);
    let other = r.on(&r.author, "worker/worker-a", "another-task", true);
    let f = Fixture::reporting("main", &checkpoint);
    let summary = handed(&f, &r.primary);
    assert!(
        summary.contains(&format!("`{task_ref}`가 이 커밋을 가리킵니다")),
        "{summary}"
    );
    assert!(
        summary.contains(&format!("`git fetch origin {checkpoint}`")),
        "{summary}"
    );
    never_the_session_ref(&summary);
    assert_eq!(
        r.fetch_fresh(&task_ref).as_deref(),
        Some(checkpoint.as_str())
    );
    assert_eq!(
        r.fetch_fresh(&checkpoint).as_deref(),
        Some(checkpoint.as_str())
    );
    assert_eq!(
        r.fetch_fresh("worker/worker-a").as_deref(),
        Some(other.as_str()),
        "the shared session ref would have started another task"
    );
}

#[test]
fn a_checkpoint_published_only_on_the_legacy_session_ref_is_handed_off_by_id() {
    let r = Remote::new();
    let checkpoint = r.on(&r.author, "worker/worker-a", "checkpoint", true);
    let f = Fixture::reporting("main", &checkpoint);
    let summary = handed(&f, &r.primary);
    assert!(
        summary.contains("가리키지 않으니 그 참조에서 시작하지 마세요"),
        "{summary}"
    );
    never_the_session_ref(&summary);
    assert_eq!(
        r.fetch_fresh(&checkpoint).as_deref(),
        Some(checkpoint.as_str())
    );
}

#[test]
fn a_checkpoint_origin_never_received_is_said_to_be_unfetchable() {
    let r = Remote::new();
    let checkpoint = r.on(
        &r.primary,
        &format!("worker/worker-a@{TASK}"),
        "local-only",
        false,
    );
    let f = Fixture::reporting("main", &checkpoint);
    let summary = handed(&f, &r.primary);
    assert!(
        summary.contains(&format!(
            "{checkpoint}은 방금 가져온 origin의 어느 대원 인계 참조에도 없습니다"
        )),
        "{summary}"
    );
    assert!(
        summary.contains("현재 main에서 수리 요청을 근거로"),
        "{summary}"
    );
    never_the_session_ref(&summary);
    assert_eq!(r.fetch_fresh(&checkpoint), None);
}

#[test]
fn a_task_ref_deleted_from_origin_after_an_earlier_fetch_is_not_named() {
    let r = Remote::new();
    let task_ref = format!("worker/worker-a@{TASK}");
    let checkpoint = r.on(&r.author, &task_ref, "checkpoint", true);
    git(
        &r.primary,
        &[
            "fetch",
            "-q",
            "origin",
            "+refs/heads/worker/*:refs/remotes/origin/worker/*",
        ],
    );
    git(&r.author, &["push", "-q", "origin", "--delete", &task_ref]);
    let f = Fixture::reporting("main", &checkpoint);
    let summary = handed(&f, &r.primary);
    assert!(!summary.contains("가리킵니다"), "{summary}");
    assert!(
        summary.contains(&format!(
            "{checkpoint}은 방금 가져온 origin의 어느 대원 인계 참조에도 없습니다"
        )),
        "{summary}"
    );
    assert_eq!(r.fetch_fresh(&task_ref), None);
}

#[test]
fn an_unreachable_origin_leaves_the_checkpoint_unchecked() {
    let r = Remote::new();
    let task_ref = format!("worker/worker-a@{TASK}");
    let checkpoint = r.on(&r.author, &task_ref, "checkpoint", true);
    let gone = r.dir.path().join("gone");
    git(
        &r.primary,
        &["remote", "set-url", "origin", gone.to_str().unwrap()],
    );
    let f = Fixture::reporting("main", &checkpoint);
    let summary = handed(&f, &r.primary);
    assert!(
        summary.contains(
            "origin에 있는지 확인하지 못했습니다: origin의 인계 참조를 가져오지 못했습니다"
        ),
        "{summary}"
    );
    assert!(
        !summary.contains("어느 대원 인계 참조에도 없습니다"),
        "{summary}"
    );
    let evidence = task(&f.db)["assessments"]
        .as_array()
        .unwrap()
        .last()
        .unwrap()["evidence"][1]["observation"]
        .as_str()
        .unwrap()
        .to_owned();
    assert!(evidence.contains("origin unchecked"), "{evidence}");
}
