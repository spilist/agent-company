// serial_queue's helpers take Overlord and pane from here.
use super::{
    Workspace,
    delivery::{Overlord, pane, until},
    import_records,
};
use serde_json::json;
use std::{
    fs,
    path::Path,
    process::Command,
    time::{Duration, Instant},
};

fn run(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap().trim().into()
}

fn assert_request_phase(w: &Workspace) -> serde_json::Value {
    let view = w.show();
    let tasks = view["journal"]["tasks"].as_array().unwrap();
    assert_eq!(
        tasks.iter().find(|t| t["id"] == "ws-request-task").unwrap()["state"]["phase"],
        "reported"
    );
    view
}

#[path = "serial_queue.rs"]
mod serial_queue;

fn workspace() -> Workspace {
    let w = Workspace::new();
    w.open();
    let records = [
        json!({"type":"session_meta","payload":{"id":"builtin-source"}}),
        json!({"type":"response_item","timestamp":"2026-12-05T00:00:00Z","payload":{"type":"message","role":"user","id":"builtin-event","content":[{"type":"input_text","text":"Be main"}]}}),
    ];
    let snapshot = import_records(
        &w,
        &w.directory.path().join("builtin-source.jsonl"),
        &records,
    );
    let source = json!({"session":"builtin-source","event":"builtin-event","snapshot":snapshot});
    w.apply("builtin-commission","commander",json!({"operation":"commission","role":"main","sessions":["worker-b","worker-a"],"scope":{"kind":"company"},"capabilities":["manage"],"source":source,"reason":"Fixture"}));
    w.apply("builtin-bind","worker-b",json!({"operation":"bind","commission":"builtin-commission","generation":0,"session":"worker-b","reason":"Fixture","evidence":[{"reference":"fixture","observation":"Registered"}]}));
    w
}

/// Poll the board at the original 200 ms pace; each `show` is one `ac` process.
fn poll<T>(what: &str, mut ready: impl FnMut() -> Option<T>) -> T {
    // A watchdog for load, as in `until`; each wait ends on an observed event.
    let deadline = Instant::now() + Duration::from_secs(120);
    loop {
        if let Some(found) = ready() {
            return found;
        }
        assert!(Instant::now() < deadline, "missing {what}");
        std::thread::sleep(Duration::from_millis(200));
    }
}

fn decide(w: &Workspace, task: &str, report: &str, actor: &str, verdict: &str) {
    let review: serde_json::Value = until("main decision notice", || {
        w.show()["comments"].as_array()?.iter().find_map(|c| {
            if c["thread"] != task || !c["id"].as_str()?.starts_with("review-needed-") {
                return None;
            }
            serde_json::from_str(c["body"].as_str()?.split_once("docs/Landing.md for ")?.1).ok()
        })
    });
    w.apply(
        &format!("judge-{report}"),
        actor,
        json!({"operation":"comment","landing_review":true,"thread":task,"report":report,
        "body":json!({"review":review,"verdict":verdict}).to_string()}),
    );
}

fn checkout<const N: usize>(root: &Path, values: [&str; N]) -> (std::path::PathBuf, [String; N]) {
    let repo = root.join("builtin-checkout");
    fs::create_dir(&repo).unwrap();
    run(&repo, &["init", "-q"]);
    run(&repo, &["branch", "-M", "main"]);
    super::upgrade_test::installer(&repo);
    let commits = values.map(|value| {
        fs::write(repo.join("input"), value).unwrap();
        run(&repo, &["add", "input", "install.sh"]);
        run(
            &repo,
            &[
                "-c",
                "user.name=Fixture",
                "-c",
                "user.email=fixture",
                "commit",
                "-qm",
                value,
            ],
        );
        run(&repo, &["rev-parse", "HEAD"])
    });
    (repo, commits)
}

fn github_fixture(root: &Path, repo: &Path, base: &str, head: &str, scenario: serde_json::Value) {
    let bare = root.join("remote.git");
    run(
        repo,
        &["clone", "-q", "--bare", ".", bare.to_str().unwrap()],
    );
    run(&bare, &["update-ref", "refs/heads/main", base]);
    run(repo, &["checkout", "-q", "--detach", head]);
    run(repo, &["remote", "add", "origin", bare.to_str().unwrap()]);
    let bin = root.join("builtin-bin");
    fs::create_dir(&bin).unwrap();
    let git = String::from_utf8(Command::new("which").arg("git").output().unwrap().stdout).unwrap();
    std::os::unix::fs::symlink(git.trim(), bin.join("real-git")).unwrap();
    for name in ["git", "gh", "reviewer"] {
        crate::process_support::fixture(&bin.join(name), &format!("github-{name}"));
    }
    crate::process_support::fixture(&root.join("fake-systemd-run"), "case-systemd-run");
    crate::process_support::fixture(&root.join("fake-systemctl"), "case-systemctl");
    super::upgrade_test::fixture_link(&bin.join("cargo"));
    fs::write(
        bin.join("scenario.json"),
        json!({"base":base,"scenario":scenario}).to_string(),
    )
    .unwrap();
    fs::write(
        root.join("repositories.json"),
        json!({"ac":repo}).to_string(),
    )
    .unwrap();
}

fn builtin_provider_flow(mode: u8) {
    let mut w = workspace();
    if mode == 0 {
        w.apply("foreign-repo", "commander", json!({"operation":"repository","slug":"foreign","remote":"https://github.com/other/repo.git","reason":"Fixture"}));
        w.apply("foreign", "commander", json!({"operation":"open","title":"Foreign","body":"Other repository","requirements":"Other work","session":"worker-a","consumer":"commander","repository":"foreign"}));
        let expected = || w.basis_for("ws-foreign-task");
        w.apply(
            "foreign-pickup",
            "worker-a",
            json!({"operation":"take","task":"ws-foreign-task","expected":expected()}),
        );
        w.apply("foreign-report", "worker-a", json!({"operation":"report","task":"ws-foreign-task","expected":expected(),"sortie":"ws-foreign-pickup","summary":"Foreign","commit":"f".repeat(40),"evidence":[{"reference":"fixture","observation":"Done"}]}));
    }
    let root = w.directory.path().canonicalize().unwrap();
    let (repo, [base, head, changed, merged]) =
        checkout(&root, ["base", "head", "changed", "merged"]);
    github_fixture(
        &root,
        &repo,
        &base,
        &head,
        json!({"mode":mode,"changed":changed,"merges":{(head.clone()):merged}}),
    );
    let bin = root.join("builtin-bin");
    let state = root.join("builtin-state.json");
    let count = root.join("builtin-merge-count");
    let trace = root.join("builtin-gh-trace");
    let attempts = root.join("builtin-merge-attempts");
    fs::write(root.join("builtin-landing"), "").unwrap();
    w.stop();
    w.start();
    if mode == 0 {
        use std::io::Write;
        let mut child = Command::new(env!("CARGO_BIN_EXE_ac"))
            .args(["workspace", "landing-github-provider"])
            .env("AC_STORE", &w.store)
            .env("AC_REPOSITORIES", root.join("repositories.json"))
            .env("AC_LANDING_GITHUB_SLUG", "ac")
            .env("AC_LANDING_GITHUB_REPO", "owner/repo")
            .env("AC_LANDING_GITHUB_CHECKOUT", &repo)
            .env("AC_LANDING_GITHUB_GH", bin.join("gh"))
            .env("AC_LANDING_GITHUB_GIT", bin.join("git"))
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        child.stdin.take().unwrap().write_all(serde_json::to_string(&json!({"operation":"open","work":{"task":"ws-foreign-task","report":"ws-foreign-report","commit":"f".repeat(40)}})).unwrap().as_bytes()).unwrap();
        let output = child.wait_with_output().unwrap();
        assert!(
            !output.status.success(),
            "foreign report was accepted at the provider boundary"
        );
        assert!(!state.exists(), "foreign report touched the GitHub fixture");
    }
    w.apply(
        "builtin-pickup",
        "worker-a",
        json!({"operation":"take","task":"ws-request-task","expected":w.basis_for("ws-request-task")}),
    );
    w.apply("builtin-report","worker-a",json!({"operation":"report","task":"ws-request-task","expected":w.basis_for("ws-request-task"),"sortie":"ws-builtin-pickup","summary":"Done","commit":head,"evidence":[{"reference":"fixture","observation":"Done"}]}));
    if matches!(mode, 0 | 1 | 2 | 3 | 4 | 6 | 9 | 10 | 11) {
        decide(
            &w,
            "ws-request-task",
            "ws-builtin-report",
            "worker-b",
            if mode == 11 { "blocker" } else { "pass" },
        );
    }
    if mode == 2 {
        // The fake moves the head after the observation that chose the merge; only the merge
        // operation's own reread of the pull can see it.
        let moved = poll("head moved inside the merge operation", || {
            let state: serde_json::Value = serde_json::from_slice(&fs::read(&state).ok()?).ok()?;
            state["moved_at"].as_u64()
        });
        // The next observation starts only after that merge operation returned.
        poll("observation after the move", || {
            fs::read_to_string(&trace)
                .ok()?
                .lines()
                .skip(moved as usize)
                .any(|call| call.contains("\"--branch\""))
                .then_some(())
        });
        assert!(
            !attempts.exists() && !fs::read_to_string(&trace).unwrap().contains("/merge"),
            "a head moved after the observation must not reach a merge request"
        );
        assert!(!count.exists(), "a moved head must not merge");
        assert_request_phase(&w);
        return;
    }
    if matches!(mode, 4 | 9 | 10 | 12) {
        // Main passes every other gate, so the named reading alone must hold the merge.
        let comments = || w.show()["comments"].as_array().cloned();
        let lookups = || {
            fs::read_to_string(&trace)
                .unwrap_or_default()
                .matches("pulls?state=all")
                .count()
        };
        if mode == 4 {
            poll("red main", || {
                w.show()["conditions"]
                    .as_array()?
                    .iter()
                    .any(|c| c["subject"] == "red main")
                    .then_some(())
            });
            poll("passed review", || {
                comments()?
                    .iter()
                    .any(|c| {
                        c["thread"] == "ws-request-task"
                            && c["body"]
                                .as_str()
                                .unwrap_or("")
                                .contains("독립 검토 (pass)")
                    })
                    .then_some(())
            });
            // A merge needs one pass to fence and one to send; observe three more.
            let seen = lookups();
            poll("later passes", || (lookups() >= seen + 3).then_some(()));
        } else {
            // The verdict the supervisor acted on, with only this boundary unread. That an
            // unknown verdict waits is landing/tests.rs's and Lean shaAction's to show.
            let (cause, other) = match mode {
                9 => ("검토자 실행 실패", "Main passed"),
                10 => ("구조화된 JSON이 아님", "Main passed"),
                _ => ("외부 검토 없음", "fake reviewer pass"),
            };
            poll(cause, || {
                comments()?
                    .iter()
                    .any(|c| {
                        let body = c["body"].as_str().unwrap_or("");
                        c["thread"] == "ws-request-task"
                            && body.contains("독립 검토 (unknown)")
                            && body.contains(cause)
                            && body.contains(other)
                            && !body.contains("PR이 아직 없음")
                    })
                    .then_some(())
            });
        }
        assert!(!count.exists(), "held report must not merge");
        assert!(
            !fs::read_to_string(&trace).unwrap().contains("/merge"),
            "held report must not request a merge"
        );
        assert_request_phase(&w);
        return;
    }
    if matches!(mode, 1 | 5 | 6 | 8 | 11) {
        // A retry asks the reported work for repair through main's comment. The restart that
        // comment triggers names no cause; worker_resume_test runs it at the reported commit.
        let repair: String = poll("repair request", || {
            if count.exists() {
                return Some(String::new());
            }
            w.show()["comments"].as_array()?.iter().find_map(|c| {
                (c["thread"] == "ws-request-task" && c["id"].as_str()?.starts_with("repair-"))
                    .then(|| c["body"].as_str().unwrap_or("").to_owned())
            })
        });
        assert!(!count.exists(), "a retried report must not merge");
        if mode == 6 {
            // The head moved after the last check: one request bound to the reported head,
            // refused, and the pull observed again before the repair request.
            let sent = fs::read_to_string(&attempts).unwrap();
            let sent: Vec<serde_json::Value> = sent
                .lines()
                .map(|line| serde_json::from_str(line).unwrap())
                .collect();
            assert_eq!(sent.len(), 1, "one merge request: {sent:?}");
            assert_eq!(
                sent[0]["sha"], head,
                "the merge must be bound to the reported head"
            );
            let calls = fs::read_to_string(&trace).unwrap();
            let refused = calls.find("/merge").unwrap();
            assert!(
                calls[refused..].contains("pulls?state=all"),
                "the refusal must be followed by a new observation"
            );
        }
        if mode == 1 {
            assert!(
                repair.contains("20") && repair.contains("run tests"),
                "test failure must name jobs and run: {repair}"
            );
        } else if mode == 5 || mode == 6 {
            assert!(
                repair.contains("\u{C8FC}\u{C778}"),
                "conflict must name owner copy: {repair}"
            );
        } else {
            assert!(
                repair.contains("독립 검토가 막았습니다")
                    && repair.contains("관찰된 주장")
                    && repair.contains(if mode == 8 {
                        "fake reviewer blocker"
                    } else {
                        "Main blocked"
                    }),
                "review blocker must be reported with reviewer detail: {repair}"
            );
            assert!(
                w.show()["comments"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|c| c["thread"] == "ws-request-task"
                        && c["body"]
                            .as_str()
                            .unwrap_or("")
                            .contains("독립 검토 (blocker)")),
                "review result must be recorded on the task conversation"
            );
        }
        return;
    }
    if mode == 3 {
        // Installing the merged commit is mode 0's check; here one rerun must lead to one merge of the reported head.
        // The fake counts before it saves; read the state once that save is complete.
        let observed: serde_json::Value = poll("merge after one rerun", || {
            let state: serde_json::Value = serde_json::from_slice(&fs::read(&state).ok()?).ok()?;
            (count.exists() && state["prs"]["1"]["merged"] == true).then_some(state)
        });
        assert_eq!(observed["reruns"], 1, "infra failure reruns once");
        assert_eq!(observed["prs"]["1"]["head"], head);
        assert!(
            !fs::read_to_string(&trace)
                .unwrap()
                .contains("update-branch"),
            "exact head must merge without update-branch"
        );
        return;
    }
    let deadline = Instant::now() + Duration::from_secs(180);
    while fs::read_to_string(w.store.join("runtime/current/revision"))
        .ok()
        .as_deref()
        != Some(&merged)
    {
        assert!(
            Instant::now() < deadline,
            "builtin did not install; state {:?}; trace {:?}",
            fs::read_to_string(&state),
            fs::read_to_string(&trace)
        );
        std::thread::sleep(Duration::from_millis(100));
    }
    assert_eq!(fs::read_to_string(count).unwrap(), "1");
    let observed: serde_json::Value = serde_json::from_slice(&fs::read(&state).unwrap()).unwrap();
    assert!(
        !fs::read_to_string(&trace)
            .unwrap()
            .contains("update-branch"),
        "exact head must merge without update-branch"
    );
    assert_eq!(observed["prs"]["1"]["head"], head);
    let view = assert_request_phase(&w);
    if mode == 0 {
        assert_eq!(
            view["journal"]["tasks"]
                .as_array()
                .unwrap()
                .iter()
                .find(|t| t["id"] == "ws-foreign-task")
                .unwrap()["state"]["phase"],
            "reported"
        );
        let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
        assert_eq!(
            db.query_row(
                "SELECT count(*) FROM landing_progress WHERE task='ws-foreign-task'",
                [],
                |r| r.get::<_, i64>(0)
            )
            .unwrap(),
            0
        );
    }
}

#[path = "builtin_cases.rs"]
mod cases;

#[test]
fn two_builtin_prs_merge_concurrently_and_install_serially() {
    let mut w = workspace();
    let root = w.directory.path().to_path_buf();
    let (repo, [base, head1, merged1, head2, merged2]) =
        checkout(&root, ["base", "head1", "merged1", "head2", "merged2"]);
    github_fixture(
        &root,
        &repo,
        &base,
        &head1,
        json!({"merges":{(head1.clone()):merged1,(head2.clone()):merged2}}),
    );
    let state = root.join("builtin-state.json");
    let trace = root.join("builtin-gh-trace");
    let gate = root.join("builtin2-install-gate");
    // Serial-install gate: upgrade waits for the gate file, so merges can both land first.
    fs::write(w.store.join("serial"), "").unwrap();
    fs::write(root.join("builtin-landing"), "").unwrap();
    w.stop();
    w.start();
    w.apply(
        "builtin2-pickup",
        "worker-a",
        json!({"operation":"take","task":"ws-request-task","expected":w.basis_for("ws-request-task")}),
    );
    w.apply("builtin2-report","worker-a",json!({"operation":"report","task":"ws-request-task","expected":w.basis_for("ws-request-task"),"sortie":"ws-builtin2-pickup","summary":"Done","commit":head1,"evidence":[{"reference":"fixture","observation":"Done"}]}));
    super::landing::take_next(&w, "builtin2-pickup2");
    w.apply("builtin2-report2", "worker-a", json!({"operation":"report","task":"ws-next-task","expected":w.basis_for("ws-next-task"),"sortie":"ws-builtin2-pickup2","summary":"Done","commit":head2,"evidence":[{"reference":"fixture","observation":"Done"}]}));
    decide(
        &w,
        "ws-request-task",
        "ws-builtin2-report",
        "worker-b",
        "pass",
    );
    decide(
        &w,
        "ws-next-task",
        "ws-builtin2-report2",
        "worker-b",
        "pass",
    );
    // Wait for both merges (two merge calls in the trace) while installs are gated.
    let until = Instant::now() + Duration::from_secs(60);
    loop {
        let lines = fs::read_to_string(&trace).unwrap_or_default();
        let merges = lines.matches("/merge").count();
        if merges == 2 {
            break;
        }
        assert!(
            Instant::now() < until,
            "both builtin PRs must merge while installs wait; trace: {lines}"
        );
        std::thread::sleep(Duration::from_millis(100));
    }
    // No install yet: runtime revision must not be the final merged commit.
    let rev = fs::read_to_string(w.store.join("runtime/current/revision")).ok();
    assert_ne!(
        rev.as_deref(),
        Some(merged2.as_str()),
        "installs must still be gated"
    );
    // Open the gate; both installs run serially and finish.
    fs::write(&gate, "").unwrap();
    let done = Instant::now() + Duration::from_secs(60);
    loop {
        let installed = fs::read_to_string(w.store.join("runtime/current/revision")).ok();
        let observed: serde_json::Value = fs::read(&state)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or(json!({}));
        let merged_count = observed["prs"]
            .as_object()
            .map(|m| m.values().filter(|pr| pr["merged"] == true).count())
            .unwrap_or(0);
        if installed.as_deref() == Some(&merged2) && merged_count == 2 {
            break;
        }
        assert!(
            Instant::now() < done,
            "both builtin PRs must install: rev={installed:?} state={observed}"
        );
        std::thread::sleep(Duration::from_millis(200));
    }
    let observed: serde_json::Value = serde_json::from_slice(&fs::read(&state).unwrap()).unwrap();
    assert_eq!(
        observed["prs"].as_object().unwrap().len(),
        2,
        "two PRs must exist: {observed}"
    );
    assert!(
        !fs::read_to_string(&trace)
            .unwrap()
            .contains("update-branch"),
        "exact head must merge without update-branch"
    );
}
