use super::*;

#[path = "report_gate_test.rs"]
mod report_gate_test;

#[test]
fn report_records_full_commit_identity_and_rejects_abbreviations() {
    let w = Workspace::new();
    w.open();
    w.apply(
        "pickup-commit",
        "worker-a",
        json!({"operation":"take","task":"ws-request-task","expected":w.basis()}),
    );
    let report = |commit: &str| json!({"operation":"report","task":"ws-request-task","expected":w.basis(),"sortie":"ws-pickup-commit","summary":"Delivered.","evidence":[{"reference":"test","observation":"Result observed."}],"commit":commit});
    w.reject("short-commit", "worker-a", report("abc123"));
    let commit = "0123456789abcdef0123456789abcdef01234567";
    w.apply("full-commit", "worker-a", report(commit));
    assert_eq!(
        w.show()["journal"]["tasks"][0]["reports"][0]["commit"],
        commit
    );
}

#[test]
fn comment_binds_to_a_report_of_the_same_work_with_its_commit() {
    let w = Workspace::new();
    w.open();
    w.apply(
        "pickup-bind",
        "worker-a",
        json!({"operation":"take","task":"ws-request-task","expected":w.basis()}),
    );
    let commit = "0123456789abcdef0123456789abcdef01234567";
    w.apply(
        "report-bind",
        "worker-a",
        json!({"operation":"report","task":"ws-request-task","expected":w.basis(),"sortie":"ws-pickup-bind","summary":"Delivered.","evidence":[{"reference":"test","observation":"Result observed."}],"commit":commit}),
    );
    // An unbound comment is stored without an anchor.
    w.apply(
        "plain",
        "commander",
        json!({"operation":"comment","thread":"ws-request-task","body":"Not on a report."}),
    );
    // A comment on the report card binds to the report and its recorded commit.
    w.apply(
        "bound",
        "commander",
        json!({"operation":"comment","thread":"ws-request-task","body":"On this report.","report":"ws-report-bind"}),
    );
    let view = w.show();
    let comments = view["comments"].as_array().unwrap();
    let plain = comments.iter().find(|c| c["id"] == "plain").unwrap();
    assert_eq!(plain["report"], serde_json::Value::Null);
    assert_eq!(plain["report_commit"], serde_json::Value::Null);
    let bound = comments.iter().find(|c| c["id"] == "bound").unwrap();
    assert_eq!(bound["report"], "ws-report-bind");
    assert_eq!(bound["report_commit"], commit);
    // A report of another work, an unknown report, and a report on a non-work
    // conversation never bind.
    w.apply(
        "other-open",
        "commander",
        json!({"operation":"open","title":"Other work","body":"Other work.","requirements":"Do other work.","session":"worker-a","consumer":"commander"}),
    );
    let other = w.show()["journal"]["tasks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] != "ws-request-task")
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let basis_of = |id: &str| {
        let v = w.show();
        let t = v["journal"]["tasks"]
            .as_array()
            .unwrap()
            .iter()
            .find(|t| t["id"] == id)
            .unwrap();
        json!({"mission_revision":1,"revision":t["state"]["revision"],"generation":t["state"]["generation"]})
    };
    w.apply(
        "other-take",
        "worker-a",
        json!({"operation":"take","task":other,"expected":basis_of(&other)}),
    );
    w.apply(
        "other-report",
        "worker-a",
        json!({"operation":"report","task":other,"expected":basis_of(&other),"sortie":"ws-other-take","summary":"Other delivered.","evidence":[{"reference":"test","observation":"Other result."}],"commit":commit}),
    );
    // A report without a commit still takes a bound reply; the commit stays null.
    w.apply(
        "third-open",
        "commander",
        json!({"operation":"open","title":"Third work","body":"Third work.","requirements":"Do third work.","session":"worker-a","consumer":"commander"}),
    );
    let third = w.show()["journal"]["tasks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] != "ws-request-task" && t["id"] != other)
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_owned();
    w.apply(
        "third-take",
        "worker-a",
        json!({"operation":"take","task":third,"expected":basis_of(&third)}),
    );
    w.apply(
        "no-commit-report",
        "worker-a",
        json!({"operation":"report","task":third,"expected":basis_of(&third),"sortie":"ws-third-take","summary":"No commit.","evidence":[{"reference":"test","observation":"No commit."}],"commit":null}),
    );
    w.apply(
        "no-commit-bound",
        "commander",
        json!({"operation":"comment","thread":third,"body":"On the no-commit report.","report":"ws-no-commit-report"}),
    );
    let view = w.show();
    let on_waiting = view["comments"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == "no-commit-bound")
        .unwrap()
        .clone();
    assert_eq!(on_waiting["report"], "ws-no-commit-report");
    assert_eq!(on_waiting["report_commit"], serde_json::Value::Null);
    // A goal conversation takes a reply on any of its tasks' reports, never on
    // another goal's.
    let mission = view["journal"]["tasks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == "ws-request-task")
        .unwrap()["mission"]
        .as_str()
        .unwrap()
        .to_owned();
    let goal = w
        .apply(
            "goal-thread",
            "commander",
            json!({"operation":"discuss","target":{"kind":"mission","id":mission},"body":"About the goal.","session":null}),
        )["result"]["thread"]
        .as_str()
        .unwrap()
        .to_owned();
    w.apply(
        "goal-bound",
        "commander",
        json!({"operation":"comment","thread":goal,"body":"On the goal's report.","report":"ws-report-bind"}),
    );
    let view = w.show();
    let on_goal = view["comments"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == "goal-bound")
        .unwrap()
        .clone();
    assert_eq!(on_goal["report"], "ws-report-bind");
    assert_eq!(on_goal["report_commit"], commit);
    w.reject(
        "other-report-on-this-work",
        "commander",
        json!({"operation":"comment","thread":"ws-request-task","body":"Wrong work.","report":"ws-other-report"}),
    );
    w.reject(
        "other-report-on-other-goal",
        "commander",
        json!({"operation":"comment","thread":goal,"body":"Wrong goal.","report":"ws-other-report"}),
    );
    w.reject(
        "missing-report",
        "commander",
        json!({"operation":"comment","thread":"ws-request-task","body":"Missing.","report":"ws-no-such-report"}),
    );
    let main = w
        .apply(
            "main-thread",
            "commander",
            json!({"operation":"discuss","target":{"kind":"main"},"body":"A main conversation.","session":null}),
        )["result"]["thread"]
        .as_str()
        .unwrap()
        .to_owned();
    w.reject(
        "report-on-main",
        "commander",
        json!({"operation":"comment","thread":main,"body":"On main.","report":"ws-report-bind"}),
    );
}

#[test]
fn intake_preserves_original_and_only_assigned_session_can_report_for_commander_review() {
    let w = Workspace::new();
    w.open();
    let view = w.show();
    assert_eq!(
        view["journal"]["missions"][0]["revisions"][0]["original"]["content"][0]["text"],
        "  Original <script>alert(1)</script>\nKeep whitespace.  "
    );
    let take = json!({"operation":"take","task":"ws-request-task","expected":w.basis()});
    w.reject("wrong-worker", "worker-b", take.clone());
    w.unchanged(|| {
        let refused = w
            .command("unknown-worker", "unknown", take.clone())
            .output()
            .unwrap();
        assert_eq!(refused.status.code(), Some(2));
    });
    w.apply("pickup", "worker-a", take.clone());
    w.apply("pickup", "worker-a", take);
    assert_eq!(
        w.show()["threads"][0]["status"]["label"],
        "Work · In progress"
    );
    let read = w.show()["comments"][0]["source"]["snapshot"].clone();
    w.apply("seen","worker-a",json!({"operation":"acknowledge","thread":"ws-request-task","comment":"request","digest":read}));
    w.apply("report","worker-a",json!({"operation":"report","task":"ws-request-task","expected":w.basis(),"sortie":"ws-pickup","summary":"Preserved and recovered.","evidence":[{"reference":"workspace:request","observation":"Original bytes match."}]}));
    assert_eq!(
        w.show()["threads"][0]["status"],
        json!({"state":"your_assessment","label":"Your assessment","needs_me":true,"also_needs_me":true})
    );
    let owner = success(
        Command::new(env!("CARGO_BIN_EXE_ac"))
            .args(["workspace", "show"])
            .arg(&w.endpoint)
            .arg(w.credential("worker-a"))
            .output()
            .unwrap(),
    );
    assert_eq!(
        owner["threads"][0]["status"],
        json!({"state":"work","label":"Work · Needs consumer assessment","needs_me":false,"also_needs_me":false})
    );
    let mut assessment = json!({"operation":"assess","task":"ws-request-task","expected":w.basis(),"report":"ws-report","verdict":"accept","summary":"I recovered the original.","evidence":[{"reference":"workspace:request","observation":"Read the preserved original."}]});
    w.reject("generic-accept", "commander", assessment.clone());
    assessment["evidence"][0]["observation"] =
        "Counterexample:  \nRuled out by comparing bytes.".into();
    w.reject("blank-counterexample", "commander", assessment.clone());
    assessment["evidence"][0]["observation"] =
        "Counterexample: <wrong outcome>\nRuled out by <observed result>".into();
    w.reject("copied-template", "commander", assessment.clone());
    assessment["evidence"][0]["observation"] = "Counterexample: Whitespace lost.\nRuled out by comparing the original bytes after restart.".into();
    w.reject("self-accept", "worker-a", assessment.clone());
    w.apply("accept", "commander", assessment);
    assert_eq!(
        w.show()["journal"]["tasks"][0]["state"]["phase"],
        "accepted"
    );
    w.reject(
        "changed-retry",
        "commander",
        json!({"operation":"comment","thread":"missing","body":"Not a real thread"}),
    );
}

#[test]
fn rejected_verdict_reaches_next_taker_in_result_and_thread() {
    let w = Workspace::new();
    w.open();
    let first = w.apply(
        "first-take",
        "worker-a",
        json!({"operation":"take","task":"ws-request-task","expected":w.basis()}),
    );
    let sortie1 = first["result"]["key"].as_str().unwrap().to_owned();
    let basis1 = w.basis();
    w.apply("first-report", "worker-a", json!({"operation":"report","gate":{"status":"pass","observation":"cargo xtask verify passed"},"task":"ws-request-task","expected":basis1,"sortie":sortie1,"summary":"First try.","evidence":[{"reference":"fixture","observation":"First."}]}));
    let basis_after_report = w.basis();
    let report_id = "ws-first-report";
    w.apply("reject", "commander", json!({"operation":"assess","task":"ws-request-task","expected":basis_after_report,"report":report_id,"verdict":"reject","summary":"Still needs the verdict comment.","evidence":[{"reference":"consumer:check","observation":"Rejected because X missing."}]}));
    let generation = w.show()["threads"][0]["generation"].as_u64().unwrap();
    w.apply("unroute", "commander", json!({"operation":"assign","thread":"ws-request-task","generation":generation,"expected":w.basis(),"session":null,"reason":"Free for next taker after reject"}));
    let basis_ready = w.basis();
    let second = w.apply(
        "second-take",
        "worker-b",
        json!({"operation":"take","task":"ws-request-task","expected":basis_ready}),
    );
    let verdict = &second["result"]["verdict"];
    assert!(!verdict.is_null());
    assert_eq!(verdict["verdict"], "reject");
    assert_eq!(verdict["summary"], "Still needs the verdict comment.");
    assert_eq!(verdict["report"], report_id);
    assert!(!verdict["requirements"].as_str().unwrap().trim().is_empty());
    assert_eq!(verdict["older_revision"], false);
    let view = w.show();
    let comments = view["comments"].as_array().unwrap();
    let delivered = comments
        .iter()
        .find(|c| c["id"] == "ws-second-take-verdict" && c["thread"] == "ws-request-task")
        .expect("verdict comment");
    let body = delivered["body"].as_str().unwrap();
    assert!(body.contains("Still needs the verdict comment."));
    assert!(body.contains("reject from ws-first-report"));
    assert!(body.contains("Rejected by commander"));
    let count = view["comments"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| c["id"] == "ws-second-take-verdict")
        .count();
    assert_eq!(count, 1);
    let replay = w.apply(
        "second-take",
        "worker-b",
        json!({"operation":"take","task":"ws-request-task","expected":basis_ready}),
    );
    assert_eq!(replay["result"]["key"], second["result"]["key"]);
    assert_eq!(
        w.show()["comments"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|c| c["id"] == "ws-second-take-verdict")
            .count(),
        1
    );
}

#[test]
fn stranded_sortie_and_revise_before_retake_still_deliver() {
    let w = Workspace::new();
    w.open();
    let first = w.apply(
        "s-first-take",
        "worker-a",
        json!({"operation":"take","task":"ws-request-task","expected":w.basis()}),
    );
    let sortie1 = first["result"]["key"].as_str().unwrap().to_owned();
    w.apply("s-first-report", "worker-a", json!({"operation":"report","gate":{"status":"fail","observation":"cargo xtask verify failed at docs check"},"task":"ws-request-task","expected":w.basis(),"sortie":sortie1,"summary":"First try.","evidence":[{"reference":"fixture","observation":"First."}]}));
    w.apply("s-reject", "commander", json!({"operation":"assess","task":"ws-request-task","expected":w.basis(),"report":"ws-s-first-report","verdict":"reject","summary":"Needs stranded handling.","evidence":[{"reference":"consumer","observation":"Rejected."}]}));
    let g1 = w.show()["threads"][0]["generation"].as_u64().unwrap();
    w.apply("s-unroute", "commander", json!({"operation":"assign","thread":"ws-request-task","generation":g1,"expected":w.basis(),"session":null,"reason":"Free"}));
    let second = w.apply(
        "s-second-take",
        "worker-b",
        json!({"operation":"take","task":"ws-request-task","expected":w.basis()}),
    );
    let sortie2 = second["result"]["key"].as_str().unwrap().to_owned();
    assert!(!second["result"]["verdict"].is_null());
    w.apply("s-wait", "worker-b", json!({"operation":"wait","task":"ws-request-task","expected":w.basis(),"sortie":sortie2,"reason":"Need commander answer","resume_when":"Commander replies","uncertain":false}));
    let g2 = w.show()["threads"][0]["generation"].as_u64().unwrap();
    w.apply("s-unroute2", "commander", json!({"operation":"assign","thread":"ws-request-task","generation":g2,"expected":w.basis(),"session":null,"reason":"Free after wait"}));
    let third = w.apply(
        "s-third-take",
        "worker-a",
        json!({"operation":"take","task":"ws-request-task","expected":w.basis()}),
    );
    assert!(
        !third["result"]["verdict"].is_null(),
        "stranded sortie must still deliver"
    );
    w.apply("s-revise", "commander", json!({"operation":"revise","task":"ws-request-task","expected":w.show()["threads"][0]["basis"]["task"]["expected"],"title":"New title","requirements":"New requirements","consumer":"commander","reason":"Need new req"}));
    let g3 = w.show()["threads"][0]["generation"].as_u64().unwrap();
    w.apply("s-unroute3", "commander", json!({"operation":"assign","thread":"ws-request-task","generation":g3,"expected":w.basis(),"session":null,"reason":"Free after revise"}));
    let fourth = w.apply(
        "s-fourth-take",
        "worker-b",
        json!({"operation":"take","task":"ws-request-task","expected":w.basis()}),
    );
    let verdict = &fourth["result"]["verdict"];
    assert!(
        !verdict.is_null(),
        "revise before retake must deliver marked, not nothing"
    );
    assert_eq!(verdict["older_revision"], true);
}

#[test]
fn report_omitted_gate_is_not_run_and_blank_is_refused_with_shape() {
    let w = Workspace::new();
    w.open();
    let pickup = w.apply(
        "pickup-gate",
        "worker-a",
        json!({"operation":"take","task":"ws-request-task","expected":w.basis()}),
    );
    let sortie = pickup["result"]["key"].as_str().unwrap().to_owned();
    let basis = w.basis();
    let out = w.command("empty-gate", "worker-a", json!({"operation":"report","gate":{"status":"pass","observation":"  "},"task":"ws-request-task","expected":basis,"sortie":sortie,"summary":"Empty gate.","evidence":[{"reference":"fixture","observation":"Done."}]})).output().unwrap();
    assert_eq!(out.status.code(), Some(2));
    let err =
        String::from_utf8_lossy(&out.stdout).to_string() + &String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("status"), "one message shows the shape: {err}");
    assert!(err.contains("cargo xtask verify passed"));
    w.apply("no-gate", "worker-a", json!({"operation":"report","task":"ws-request-task","expected":basis,"sortie":sortie,"summary":"No gate.","evidence":[{"reference":"fixture","observation":"Done."}]}));
    let view = w.show();
    assert_eq!(
        view["journal"]["tasks"][0]["reports"][0]["gate"]["status"],
        "not_run"
    );
    assert!(
        view["journal"]["tasks"][0]["reports"][0]["gate"]["observation"]
            .as_str()
            .unwrap()
            .contains("gate result not supplied; execution unknown")
    );
}

#[test]
fn cancel_and_assign_alone_deliver_no_verdict() {
    let w = Workspace::new();
    w.open();
    let first = w.apply(
        "c-first-take",
        "worker-a",
        json!({"operation":"take","task":"ws-request-task","expected":w.basis()}),
    );
    let sortie1 = first["result"]["key"].as_str().unwrap().to_owned();
    w.apply("c-first-report", "worker-a", json!({"operation":"report","gate":{"status":"pass","observation":"cargo xtask verify passed"},"task":"ws-request-task","expected":w.basis(),"sortie":sortie1,"summary":"First try.","evidence":[{"reference":"fixture","observation":"First."}]}));
    w.apply("c-reject", "commander", json!({"operation":"assess","task":"ws-request-task","expected":w.basis(),"report":"ws-c-first-report","verdict":"reject","summary":"Needs no verdict after cancel.","evidence":[{"reference":"consumer","observation":"Rejected."}]}));
    w.apply("c-cancel", "commander", json!({"operation":"cancel","task":"ws-request-task","expected":w.basis(),"reason":"Stop work"}));
    assert!(
        w.show()["comments"]
            .as_array()
            .unwrap()
            .iter()
            .all(|c| c["id"].as_str().is_none_or(|s| !s.contains("-verdict")))
    );
    let w2 = Workspace::new();
    w2.open();
    let p1 = w2.apply(
        "a-first-take",
        "worker-a",
        json!({"operation":"take","task":"ws-request-task","expected":w2.basis()}),
    );
    let s1 = p1["result"]["key"].as_str().unwrap().to_owned();
    w2.apply("a-first-report", "worker-a", json!({"operation":"report","gate":{"status":"pass","observation":"cargo xtask verify passed"},"task":"ws-request-task","expected":w2.basis(),"sortie":s1,"summary":"First try.","evidence":[{"reference":"fixture","observation":"First."}]}));
    w2.apply("a-reject", "commander", json!({"operation":"assess","task":"ws-request-task","expected":w2.basis(),"report":"ws-a-first-report","verdict":"reject","summary":"Needs no verdict before take.","evidence":[{"reference":"consumer","observation":"Rejected."}]}));
    let g = w2.show()["threads"][0]["generation"].as_u64().unwrap();
    w2.apply("a-assign", "commander", json!({"operation":"assign","thread":"ws-request-task","generation":g,"expected":w2.basis(),"session":"worker-b","reason":"Assign only"}));
    assert!(
        w2.show()["comments"]
            .as_array()
            .unwrap()
            .iter()
            .all(|c| c["id"].as_str().is_none_or(|s| !s.contains("-verdict")))
    );
}

fn git(repo: &std::path::Path, args: &[&str]) -> String {
    let output = std::process::Command::new("git")
        .current_dir(repo)
        .args(args)
        .output()
        .unwrap();
    assert!(output.status.success(), "{args:?}: {output:?}");
    String::from_utf8_lossy(&output.stdout).trim().to_owned()
}

fn commit_in(repo: &std::path::Path, name: &str) -> String {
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

#[test]
fn concurrent_members_sharing_a_session_name_each_record_a_report_without_moving_another_handoff() {
    let w = Workspace::new();
    w.open();
    w.apply(
        "second-open",
        "commander",
        json!({"operation":"open","title":"Second work","body":"Second work.","requirements":"Do the second work.","session":"worker-a","consumer":"commander"}),
    );
    let tasks = ["ws-request-task", "ws-second-open-task"];
    // Two members run under the one session name worker-a and each holds its own task.
    let handoffs: Vec<String> = tasks
        .iter()
        .enumerate()
        .map(|(n, task)| {
            let taken = w.apply(
                &format!("take-{n}"),
                "worker-a",
                json!({"operation":"take","task":task,"expected":w.basis_for(task)}),
            );
            taken["result"]["handoff"].as_str().unwrap().to_owned()
        })
        .collect();
    assert_eq!(
        handoffs,
        [
            "worker/worker-a@ws-request-task",
            "worker/worker-a@ws-second-open-task"
        ]
    );

    let root = w.directory.path().join("git");
    let origin = root.join("origin");
    std::fs::create_dir_all(&origin).unwrap();
    git(&origin, &["init", "-q", "--bare", "-b", "main"]);
    let shared = root.join("shared");
    let path = |p: &std::path::Path| p.to_str().unwrap().to_owned();
    git(&root, &["clone", "-q", &path(&origin), &path(&shared)]);
    commit_in(&shared, "base");
    git(&shared, &["push", "-q", "origin", "HEAD:refs/heads/main"]);
    // An earlier report of the same session still waits at the session-wide branch.
    git(&shared, &["switch", "-qc", "worker/worker-a"]);
    let held = commit_in(&shared, "held");
    git(&shared, &["push", "-q", "origin", "worker/worker-a"]);
    git(&shared, &["switch", "-q", "--detach", "main"]);
    // Both members are linked worktrees of one shared checkout, as slots are.
    let mut commits = Vec::new();
    for (n, handoff) in handoffs.iter().enumerate() {
        let tree = root.join(format!("slot-{n}"));
        git(
            &shared,
            &["worktree", "add", "-q", "-b", handoff, &path(&tree), "main"],
        );
        commits.push(commit_in(&tree, &format!("work-{n}")));
    }
    for (n, handoff) in handoffs.iter().enumerate() {
        git(
            &root.join(format!("slot-{n}")),
            &["push", "-q", "origin", handoff],
        );
    }
    let primary = root.join("primary");
    git(&root, &["clone", "-q", &path(&origin), &path(&primary)]);
    std::fs::write(
        w.directory.path().join("repositories.json"),
        json!({"ac": primary}).to_string(),
    )
    .unwrap();
    std::fs::remove_file(w.store.join("report-commit-fixture")).unwrap();

    let report = |task: &str, n: usize, commit: &str| json!({"operation":"report","task":task,"expected":w.basis_for(task),"sortie":format!("ws-take-{n}"),"summary":"Delivered.","evidence":[{"reference":"test","observation":"Result observed."}],"commit":commit});
    w.reject("crossed", "worker-a", report(tasks[0], 0, &commits[1]));
    w.reject("shared-ref", "worker-a", report(tasks[0], 0, &held));
    for (n, task) in tasks.iter().enumerate() {
        w.apply(
            &format!("report-{n}"),
            "worker-a",
            report(task, n, &commits[n]),
        );
    }
    let view = w.show();
    for (n, task) in tasks.iter().enumerate() {
        let recorded = view["journal"]["tasks"]
            .as_array()
            .unwrap()
            .iter()
            .find(|t| t["id"] == *task)
            .unwrap();
        assert_eq!(recorded["state"]["phase"], "reported");
        assert_eq!(recorded["reports"][0]["commit"], commits[n]);
    }
    let tips = |repo: &std::path::Path, prefix: &str| {
        git(
            repo,
            &[
                "for-each-ref",
                "--format=%(refname:lstrip=2) %(objectname)",
                prefix,
            ],
        )
    };
    let expected = format!(
        "worker/worker-a {held}\n{} {}\n{} {}",
        handoffs[0], commits[0], handoffs[1], commits[1]
    );
    assert_eq!(tips(&origin, "refs/heads/worker"), expected);
    assert_eq!(tips(&shared, "refs/heads/worker"), expected);
}
