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
    super::upgrade_test::fixture_link(&root.join("fake-systemd-run"));
    super::upgrade_test::fixture_link(&root.join("unit-status"));
    super::upgrade_test::fixture_link(&bin.join("cargo"));
    set_scenario(&bin, base, scenario);
    fs::write(
        root.join("repositories.json"),
        json!({"ac":repo}).to_string(),
    )
    .unwrap();
}

fn set_scenario(bin: &Path, base: &str, scenario: serde_json::Value) {
    // The reviewer and GitHub double can read the file during a change.
    let next = bin.join("next.json");
    fs::write(&next, json!({"base":base,"scenario":scenario}).to_string()).unwrap();
    fs::rename(next, bin.join("scenario.json")).unwrap();
}

fn builtin_provider_flow(mode: u8) {
    let mut w = workspace();
    let root = w.directory.path().canonicalize().unwrap();
    let (repo, [base, head, changed, merged]) =
        checkout(&root, ["base", "head", "changed", "merged"]);
    let scenario = |mode| json!({"mode":mode,"changed":changed,"merges":{(head.clone()):merged}});
    // Observe the missing external review (12) before it arrives with a blocker (11).
    let initial = if mode == 11 { 12 } else { mode };
    github_fixture(&root, &repo, &base, &head, scenario(initial));
    let bin = root.join("builtin-bin");
    let state = root.join("builtin-state.json");
    let count = root.join("builtin-merge-count");
    let trace = root.join("builtin-gh-trace");
    let attempts = root.join("builtin-merge-attempts");
    fs::write(root.join("builtin-landing"), "").unwrap();
    w.stop();
    w.start();
    w.apply(
        "builtin-pickup",
        "worker-a",
        json!({"operation":"take","task":"ws-request-task","expected":w.basis_for("ws-request-task")}),
    );
    w.apply("builtin-report","worker-a",json!({"operation":"report","task":"ws-request-task","expected":w.basis_for("ws-request-task"),"sortie":"ws-builtin-pickup","summary":"Done","commit":head,"evidence":[{"reference":"fixture","observation":"Done"}]}));
    let assert_no_merge = || {
        assert!(!count.exists(), "report must not merge");
        assert!(
            !attempts.exists() && !fs::read_to_string(&trace).unwrap().contains("/merge"),
            "report must not request a merge"
        );
    };
    if mode == 11 {
        cases::review_holds(&w, &attempts, "외부 검토 없음", "fake reviewer pass");
        assert_no_merge();
        assert_request_phase(&w);
        set_scenario(&bin, &base, scenario(11));
    }
    if matches!(mode, 1 | 2 | 4 | 6 | 9 | 10 | 11) {
        decide(
            &w,
            "ws-request-task",
            "ws-builtin-report",
            "worker-b",
            if mode == 11 { "blocker" } else { "pass" },
        );
    }
    if matches!(mode, 2 | 4 | 9 | 10) {
        // Main passes every other gate, so the named reading alone must hold the merge.
        let lookups = || {
            fs::read_to_string(&trace)
                .unwrap_or_default()
                .matches("pulls?state=all")
                .count()
        };
        if mode == 2 {
            cases::merge_operation_saw_the_head_move(&state, &trace);
        } else if mode == 4 {
            poll("red main", || {
                w.show()["conditions"]
                    .as_array()?
                    .iter()
                    .any(|c| c["subject"] == "red main")
                    .then_some(())
            });
            poll("passed review", || {
                w.show()["comments"]
                    .as_array()?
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
            if mode == 9 {
                cases::review_holds(&w, &attempts, "검토자 실행 실패", "Main passed");
                // Only a fresh reviewer run can observe the changed failure on this approved PR.
                set_scenario(&bin, &base, scenario(10));
            }
            cases::review_holds(&w, &attempts, "구조화된 JSON이 아님", "Main passed");
        }
        assert_no_merge();
        assert_request_phase(&w);
    } else {
        // A retry asks the reported work for repair through main's comment. The restart that
        // comment triggers names no cause; worker_resume_test runs it at the reported commit.
        let repair: String = poll("repair request", || {
            if count.exists() || (matches!(mode, 8 | 11) && attempts.try_exists().unwrap()) {
                return Some(String::new());
            }
            w.show()["comments"].as_array()?.iter().find_map(|c| {
                (c["thread"] == "ws-request-task" && c["id"].as_str()?.starts_with("repair-"))
                    .then(|| c["body"].as_str().unwrap_or("").to_owned())
            })
        });
        assert!(!count.exists(), "a retried report must not merge");
        if mode == 6 {
            cases::one_refused_request_for_the_reported_head(&attempts, &trace, &head);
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
            assert_no_merge();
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
    }
}

#[path = "builtin_cases.rs"]
mod cases;

#[test]
fn two_builtin_prs_merge_concurrently_and_install_serially() {
    use std::io::Write;
    let mut w = workspace();
    w.apply("foreign-repo", "commander", json!({"operation":"repository","slug":"foreign","remote":"https://github.com/other/repo.git","reason":"Fixture"}));
    w.apply("foreign", "commander", json!({"operation":"open","title":"Foreign","body":"Other repository","requirements":"Other work","session":"worker-a","consumer":"commander","repository":"foreign"}));
    let expected = || w.basis_for("ws-foreign-task");
    w.apply(
        "foreign-pickup",
        "worker-a",
        json!({"operation":"take","task":"ws-foreign-task","expected":expected()}),
    );
    w.apply("foreign-report", "worker-a", json!({"operation":"report","task":"ws-foreign-task","expected":expected(),"sortie":"ws-foreign-pickup","summary":"Foreign","commit":"f".repeat(40),"evidence":[{"reference":"fixture","observation":"Done"}]}));
    let root = w.directory.path().canonicalize().unwrap();
    let (repo, [base, head1, merged1, ahead, head2, merged2]) = checkout(
        &root,
        ["base", "head1", "merged1", "ahead", "head2", "merged2"],
    );
    github_fixture(
        &root,
        &repo,
        &base,
        &head1,
        // sha_rerun_irrelevant_when_settled leaves two real boundaries to observe:
        // install a green ancestor, then retry only the cancelled head and install the tip.
        json!({"cancel":head2,"advance":{(merged1.clone()):ahead},
          "merges":{(head1.clone()):merged1,(head2.clone()):merged2}}),
    );
    let state = root.join("builtin-state.json");
    let trace = root.join("builtin-gh-trace");
    // Hold the first real upgrade until the other report has merged.
    let mut gate = fs::File::create(w.store.join("serial")).unwrap();
    gate.write_all(b"ws-builtin2-report").unwrap();
    gate.lock().unwrap();
    let launches = root.join("launches");
    let runtime = w.store.join("runtime/current/revision");
    let pending = w.store.join("runtime/upgrade-pending");
    fs::write(root.join("builtin-landing"), "").unwrap();
    w.stop();
    // Isolate the foreign request from the server's routine main checks.
    let bin = root.join("builtin-bin");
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
    assert!(
        !trace.try_exists().unwrap(),
        "foreign report reached GitHub"
    );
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
    poll("first upgrade", || {
        fs::read_to_string(&pending)
            .ok()?
            .trim_end()
            .ends_with(&merged1)
            .then_some(())
    });
    decide(
        &w,
        "ws-next-task",
        "ws-builtin2-report2",
        "worker-b",
        "pass",
    );
    let state = poll("both merges before the first installation", || {
        let state: serde_json::Value = serde_json::from_slice(&fs::read(&state).ok()?).ok()?;
        let prs = state["prs"].as_object()?;
        (prs.len() == 2 && prs.values().all(|pr| pr["merged"] == true)).then_some(state)
    });
    for head in [&head1, &head2] {
        assert!(
            state["prs"]
                .as_object()
                .unwrap()
                .values()
                .any(|pr| pr["head"] == *head)
        );
    }
    assert_eq!(state["reruns"], 1);
    assert_eq!(
        fs::read_to_string(&launches).unwrap(),
        format!("{merged1}\n")
    );
    assert!(!runtime.exists());
    gate.unlock().unwrap();
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    poll("two confirmed installations", || {
        let done: i64 = db
            .query_row(
                "SELECT count(*) FROM landing_progress WHERE status='done'
             AND report IN ('ws-builtin2-report','ws-builtin2-report2')",
                [],
                |row| row.get(0),
            )
            .unwrap();
        (done == 2).then_some(())
    });
    assert!(!w.store.join("landing-install.json").exists() && !pending.exists());
    assert_eq!(fs::read_to_string(&runtime).unwrap(), merged2);
    assert_eq!(
        fs::read_to_string(&launches).unwrap(),
        format!("{merged1}\n{merged2}\n")
    );
    let trace = fs::read_to_string(trace).unwrap();
    let mut writes = trace
        .lines()
        .filter(|line| line.contains("/merge") || line.contains("\"rerun\""));
    assert!(writes.next().unwrap().contains("/merge"));
    let retry: Vec<String> = serde_json::from_str(writes.next().unwrap()).unwrap();
    assert_eq!(&retry[..3], ["run", "rerun", "20"]);
    assert!(writes.next().unwrap().contains("/merge"));
    assert_eq!(writes.next(), None);
    assert!(!trace.contains("update-branch"));
    let view = assert_request_phase(&w);
    assert_eq!(
        view["journal"]["tasks"]
            .as_array()
            .unwrap()
            .iter()
            .find(|t| t["id"] == "ws-foreign-task")
            .unwrap()["state"]["phase"],
        "reported"
    );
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
