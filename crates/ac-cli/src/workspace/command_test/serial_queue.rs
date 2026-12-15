use super::{Workspace, run, workspace};
use crate::upgrade_test::{fixture_link, installer};
use serde_json::{Value, json};
use std::fs;

#[path = "serial_queue/helpers.rs"]
mod helpers;
use helpers::{handoff_while_waiting, pause, twice, wait, web_trial};

#[test]
fn automatic_queue_reviews_only_the_integration_and_waits_through_install() {
    exercise_queue(false);
}

#[test]
fn closing_the_exact_integration_before_verify_lets_the_next_report_publish() {
    exercise_queue(true);
}

fn exercise_queue(close_first: bool) {
    let mut w = workspace();
    let root = w.directory.path().canonicalize().unwrap();
    let repo = root.join("builtin-checkout");
    let bin = root.join("builtin-bin");
    fs::create_dir_all(repo.join("tools")).unwrap();
    fs::create_dir(repo.join("web")).unwrap();
    fs::write(repo.join("web/look.mjs"), "").unwrap();
    fs::write(repo.join("web/package.json"), "{}").unwrap();
    fs::create_dir(&bin).unwrap();
    for file in [
        "builtin-bin/git",
        "builtin-bin/gh",
        "builtin-bin/cargo",
        "builtin-bin/npm",
        "builtin-bin/node",
        "fake-systemd-run",
        "unit-status",
    ] {
        fixture_link(&root.join(file));
    }
    let git = |args: &[&str]| run(&repo, args);
    git(&["init", "-qb", "main"]);
    git(&["config", "user.name", "Fixture"]);
    git(&["config", "user.email", concat!("fixture@", "example.test")]);
    git(&["init", "--bare", "-q", ".git/origin"]);
    git(&["remote", "add", "origin", ".git/origin"]);
    installer(&repo);
    fs::write(repo.join("tools/public-exceptions.txt"), "").unwrap();
    git(&["add", "."]);
    git(&["commit", "-qm", "base"]);
    git(&["push", "origin", "main"]);
    let mut base = git(&["rev-parse", "main"]);
    let mut reports = Vec::new();
    w.apply(
        "six-goals",
        "commander",
        json!({"operation":"wip","limit":6,"reason":"Exercise six independent reports"}),
    );
    for name in [
        "manual",
        "decision-a",
        "decision-b",
        "first",
        "second",
        "third",
    ] {
        git(&["switch", "-qc", name, "main"]);
        let file = if name == "second" { "web/second" } else { name };
        fs::write(repo.join(file), name).unwrap();
        git(&["add", file]);
        git(&["commit", "-qm", name]);
        let commit = git(&["rev-parse", "HEAD"]);
        let task = if name == "manual" {
            "ws-request-task".to_owned()
        } else {
            w.apply(name,"commander",json!({"operation":"open","title":name,"body":"Queue fixture","requirements":"Land the change","session":"worker-a","consumer":"commander"}));
            reports.push(commit.clone());
            format!("ws-{name}-task")
        };
        w.apply(
            &format!("{name}-take"),
            "worker-a",
            json!({"operation":"take","task":task,"expected":w.basis_for(&task)}),
        );
        let marker = if name == "manual" {
            "fixture"
        } else {
            "ac:queue"
        };
        let mode = if name.starts_with("decision") {
            "decision"
        } else {
            "routine"
        };
        w.apply(
            &format!("{name}-report"),
            "worker-a",
            json!({"operation":"report","task":task,"expected":w.basis_for(&task),
            "sortie":format!("ws-{name}-take"),"summary":"Done","commit":commit,
            "gate":{"status":"pass","observation":"Verified locally"},
            "evidence":[{"reference":marker,"observation":mode}]}),
        );
    }
    git(&["switch", "-q", "main"]);
    let save = |file: &str, data: Value| {
        let tmp = root.join("staging");
        fs::write(&tmp, data.to_string()).unwrap();
        fs::rename(tmp, root.join(file)).unwrap();
    };
    save("repositories.json", json!({"ac":repo}));
    for file in ["serial-queue", "builtin-landing"] {
        fs::write(root.join(file), "").unwrap();
    }
    w.stop();
    w.start();
    let revision = w.store.join("runtime/current/revision");
    let hold = repo.join(".git/ac-landing-pending");
    // One publication lane: at most one recorded publisher, however many reports wait.
    let branches = || git(&["ls-remote", "--heads", "origin", "ac-report-*"]);
    // Publications follow the lane: one new branch per turn. A report waiting for main's choice is
    // rebuilt once main moves past its base; the commander's hold on decision-b keeps it parked.

    let store = w.store.clone();
    let lane = move || -> Vec<String> {
        let db = rusqlite::Connection::open(store.join("journal.sqlite3")).unwrap();
        db.prepare("SELECT report FROM landing_checks WHERE json_valid(snapshot) AND json_type(snapshot,'$.publishing')='true'")
            .unwrap()
            .query_map([], |row| row.get(0))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap()
    };
    // The second integration cannot capture its screen. The third can land while it yields.
    // Main has moved past decision-a's base, so it is integrated again and parks on the new base
    // before the second needs a new publication there.
    let mut failed_screen_head = None;
    for (turn, position) in [0usize, 1, 2, 3, 4, 0, 3].into_iter().enumerate() {
        let report = &reports[position];
        let index = position.saturating_sub(2);
        wait(&root, "PR creation", || root.join("created").exists());
        let find = || {
            let bytes = fs::read(root.join("created")).ok()?;
            serde_json::Deserializer::from_slice(&bytes)
                .into_iter::<Value>()
                .flatten()
                .find_map(|pr| {
                    let branch = pr["head"].as_str()?.to_owned();
                    let head = git(&["rev-parse", &format!("origin/{branch}")]);
                    (git(&["show", "-s", "--format=%P", &head]) == format!("{base} {report}"))
                        .then_some((branch, head))
                })
        };
        wait(&root, "matching integration", || find().is_some());
        let (branch, head) = find().unwrap();
        let branch = branch.as_str();
        assert_eq!(
            branches().lines().count(),
            turn + 1,
            "publications before turn {turn}: {}",
            fs::read_to_string(root.join("created")).unwrap_or_default()
        );
        assert_eq!(
            git(&["show", "-s", "--format=%P", &head]),
            format!("{base} {report}")
        );
        assert!(lane().len() <= 1, "one publication lane: {:?}", lane());
        if close_first && turn == 1 {
            assert_eq!(lane(), ["ws-decision-b-report"]);
            assert!(!hold.exists() && !root.join("sent").exists());
            assert_eq!(
                serde_json::Deserializer::from_slice(&fs::read(root.join("created")).unwrap())
                    .into_iter::<Value>()
                    .count(),
                2
            );
            return;
        }
        let tree = git(&["rev-parse", &format!("{head}^{{tree}}")]);
        let merged = git(&[
            "commit-tree",
            &tree,
            "-p",
            &base,
            "-p",
            &head,
            "-m",
            "merge",
        ]);
        let owner = json!({"full_name":"spilist/agent-company"});
        let pr = json!({"number":7,"node_id":"pr","state":"open","mergeable":true,"draft":false,
            "head":{"ref":branch,"sha":head,"repo":owner},"base":{"ref":"main","sha":base,"repo":owner},
            "changed_files":1,"user":{"login":"worker"}});
        save("pr", pr.clone());
        // The publication lookup needs the branch file before the next pass observes it.
        save(branch, pr.clone());
        let filename = match index {
            0 => "first",
            1 => "web/second",
            _ => "third",
        };
        save("files", json!([{"filename":filename,"status":"added"}]));
        if close_first {
            save("ci", json!({"workflow_runs":[]}));
            wait(&root, "no Verify run yet", || {
                fs::read_to_string(root.join("server.stderr"))
                    .unwrap_or_default()
                    .contains(&format!("No Verify pull_request run found for {head}"))
            });
            assert_eq!(lane(), ["ws-decision-a-report"]);
            let mut closed = pr.clone();
            closed["state"] = json!("closed");
            closed["merged_at"] = Value::Null;
            save(branch, closed);
            continue;
        }
        let green = |sha: &str| {
            save(
                "original-jobs",
                json!({"total_count":1,"jobs":[{"name":"verify","run_id":8,"run_attempt":1,"head_sha":sha,"conclusion":"success"}]}),
            );
            let original = json!({"id":8,"run_attempt":1,"event":"push","name":"Verify","head_sha":sha,
                "head_branch":"main","status":"completed","conclusion":"success"});
            save("main", json!({"workflow_runs":[original]}));
            save("original", original);
        };
        green(&base);
        let mut comments = json!([{"id":12,"user":{"login":"spilist"},
            "body":format!("Independent review · Ready\nReviewed head: {head}\nBase: {base}\n\nNo blockers.")}]);
        save("comments", comments.clone());
        let name = ["decision-a", "decision-b", "first", "second", "third"][position];
        let task = format!("ws-{name}-task");
        let task = task.as_str();

        let current = format!("ws-{name}-report");
        let current = current.as_str();
        let clock = (turn == 4).then(|| {
            for channel in ["comments", "reviews", "inline"] {
                save(channel, json!([]));
            }
            helpers::elapsed(&repo, task, current, report, &head, &base)
        });
        if turn == 2 {
            // An earlier review names another head: the receipt waits until the new one arrives.
            save(
                "comments",
                json!([{"id":12,"user":{"login":"spilist"},
                "body":"Independent review · Ready\nReviewed head: 0000000000000000000000000000000000000000\nBase: 0000000000000000000000000000000000000000\n\nNo blockers."}]),
            );
            // A run in flight keeps the lane: no second integration may be published meanwhile.
            save(
                "ci",
                json!({"workflow_runs":[{"id":9,"event":"pull_request","name":"Verify","head_sha":head,
                "status":"in_progress","conclusion":null,"pull_requests":[pr]}]}),
            );
            wait(&root, "CI in flight", || {
                fs::read_to_string(root.join("server.stderr"))
                    .unwrap_or_default()
                    .contains("status in_progress")
            });
            assert_eq!(
                lane(),
                vec![current.to_owned()],
                "{}",
                fs::read_to_string(root.join("server.stderr")).unwrap_or_default()
            );
            assert_eq!(branches().lines().count(), turn + 1);
            assert!(!helpers::notified(&w, task, &head), "still waiting for CI");
            helpers::check_wait(&w.show(), task, "Check publication", true);
            // Fail each read once with Verify still active. A subsequent observation of
            // the same run proves the holder resumed before anybody else could publish.
            for prefix in [
                "actions/workflows/verify.yml/runs?event=pull_request",
                "pulls/7",
                "pulls?",
            ] {
                let pending = || {
                    fs::read_to_string(root.join("server.stderr"))
                        .unwrap_or_default()
                        .matches("status in_progress")
                        .count()
                };
                let before = pending();
                fs::write(root.join("staging"), prefix).unwrap();
                fs::rename(root.join("staging"), root.join("fail-read")).unwrap();
                wait(&root, "failed GitHub read", || {
                    root.join("read-failed").exists()
                });
                fs::remove_file(root.join("read-failed")).unwrap();
                wait(&root, "same Verify run resumed", || pending() > before);
                assert_eq!(lane(), vec![current.to_owned()]);
                assert_eq!(branches().lines().count(), turn + 1);
            }
        }
        save(
            "jobs",
            json!({"total_count":2,"jobs":[{"name":"verify","head_sha":head,"conclusion":"success",
            "steps":[{"name":format!("Record tree for PR #7 base {base} merge {merged}"),"conclusion":"success"},{"name":format!("Verified tree {tree}"),"conclusion":"success"}]},
            {"name":"docs","head_sha":head,"conclusion":"success"}]}),
        );
        save(
            "ci",
            json!({"workflow_runs":[{"id":9,"event":"pull_request","name":"Verify","head_sha":head,
            "status":"completed","conclusion":"success","pull_requests":[pr]}]}),
        );
        if turn == 2 {
            // The next external review has not arrived. The lane must stay with this report;
            // releasing it here would publish a second integration on the same base.
            wait(&root, "review pending", || {
                fs::read_to_string(root.join("server.stderr"))
                    .unwrap_or_default()
                    .contains("No complete Independent review")
            });
            assert_eq!(
                lane(),
                vec![current.to_owned()],
                "{}",
                fs::read_to_string(root.join("server.stderr")).unwrap_or_default()
            );
            assert_eq!(branches().lines().count(), turn + 1);
            save("comments", comments.clone());
        }
        let mut closed = pr.clone();
        closed["merged"] = json!(true);
        closed["merge_commit_sha"] = json!(merged);
        save("merged", closed);
        save(
            "commit",
            json!({"sha":merged,"tree":{"sha":tree},"parents":[{"sha":base},{"sha":head}]}),
        );
        if index == 1 {
            git(&["push", "origin", &format!("+{head}:refs/pull/7/merge")]);
        }
        if turn == 3 {
            failed_screen_head = Some(head.clone());
            wait(&root, "screen failure yields", || {
                fs::read_to_string(root.join("server.stderr"))
                    .unwrap_or_default()
                    .contains("differ from Verify")
            });
            assert!(!hold.exists() && !root.join("sent").exists());
            continue;
        }
        if turn == 6 {
            pause(&w, task, "pause-merge", "worker-b");
        }
        if index == 1 {
            web_trial(&root, &repo, &merged);
        }
        if turn <= 2 {
            // External review has arrived, but main has yet to interpret it.
            wait(&root, "main review pending", || {
                w.show()["comments"].as_array().unwrap().iter().any(|c| {
                    c["thread"] == task && c["id"].as_str().unwrap().starts_with("review-needed-")
                })
            });
            assert_eq!(lane(), vec![current.to_owned()]);
            assert_eq!(branches().lines().count(), turn + 1);
        }
        assert!(!helpers::notified(&w, task, &head), "undecided");
        if clock.is_some() {
            helpers::judge_silence(&w, task, current, &Value::Null);
        } else {
            helpers::judge(&w, task, current, &head, turn == 5);
        }
        if position < 2 {
            // Turn 5 parks decision-a again on the new base; decision-b's hold keeps it unpublished.
            helpers::parked(&mut w, &root, turn.min(1) + 1, turn == 1, task, &head);
            assert!(!hold.exists() && !root.join("sent").exists());
            continue;
        }
        if turn == 6 {
            handoff_while_waiting(
                &mut w,
                &root,
                task,
                current,
                &head,
                failed_screen_head.as_deref().unwrap(),
            );
        }
        wait(&root, "merge", || root.join("sent").exists());
        git(&["push", "origin", &format!("{merged}:refs/heads/main")]);
        if index == 1 {
            let saved: Value = serde_json::from_slice(&fs::read(&hold).unwrap()).unwrap();
            let screens = &saved["screens"];
            assert_eq!(screens["merge"], merged);
            assert_eq!(screens["outcome"], "no visible change");
            assert_eq!(screens["photos"].as_array().unwrap().len(), 12);
        }
        if turn == 6 {
            comments
                .as_array_mut()
                .unwrap()
                .push(json!({"id":13,"user":{"login":"worker"},"body":"Follow-up evidence"}));
            save("comments", comments.clone());
        }
        wait(&root, "old push held", || {
            fs::read_to_string(root.join("server.stderr"))
                .unwrap_or_default()
                .contains(&format!("No matching Verify push run for {merged}"))
        });
        assert!(hold.exists());
        assert_ne!(fs::read_to_string(&revision).ok(), Some(merged.clone()));
        assert!(lane().len() <= 1, "one publication lane: {:?}", lane());
        let sent: Value = serde_json::from_slice(&fs::read(root.join("sent")).unwrap()).unwrap();
        assert_eq!(sent["sha"], head);
        if clock.is_some() {
            save("inline", json!([{"id":42}]));
        }
        green(&merged);
        if let Some(path) = clock {
            twice(&root, "inline-reads");
            assert!(!path.exists());
            assert!(!w.store.join("landing-install.json").exists());
            let prior = serde_json::from_slice::<Value>(&fs::read(&hold).unwrap()).unwrap();
            save("comments", comments.clone());
            helpers::judge_silence(&w, task, current, &prior["review"]);
        }
        if turn == 6 {
            let log = || fs::read_to_string(root.join("server.stderr")).unwrap();
            let reason = "Installation decision no longer clear";
            let original = fs::read(&hold).unwrap();
            let prior = &serde_json::from_slice::<Value>(&original).unwrap()["review"];
            let evidence = helpers::notice(&w, task, prior);
            assert!(!w.store.join("landing-install.json").exists());
            assert_eq!(fs::read(&hold).unwrap(), original);
            let decide = |key: &str, verdict: &str| {
                w.apply(
                    key,
                    "worker-a",
                    json!({"operation":"comment","landing_review":true,"thread":task,"report":current,
                    "body":json!({"review":evidence,"verdict":verdict}).to_string()}),
                );
            };
            pause(&w, task, "pause-install", "worker-a");
            decide("pass-reply", "pass");
            wait(&root, "late question", || log().contains(reason));
            fs::write(root.join("count-polls"), "").unwrap();
            twice(&root, "polls");
            assert!(!w.store.join("landing-install.json").exists() && hold.exists());
            decide("late-block", "blocker");
            w.apply("clear-install", "commander", json!({"operation":"withdraw_question","thread":helpers::elsewhere(&w),"question":"pause-install","reason":"Settled"}));
            wait(&root, "late main blocker", || {
                log().contains("Installation review held")
            });
            assert!(!w.store.join("landing-install.json").exists() && hold.exists());
            decide("resolve-block", "pass");
            assert_eq!(log().matches(reason).count(), 1);
            wait(&root, "installation reserved", || {
                w.store.join("landing-install.json").exists()
                    && fs::read_to_string(&revision).ok() == Some(merged.clone())
            });
            w.stop();
            let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
            // An unrelated superseded report must not prevent the owner from completing.
            db.execute("INSERT INTO landing_progress(task,report,status) VALUES('superseded','old','active')", []).unwrap();
            assert!(hold.exists() && w.store.join("landing-install.json").exists());
            comments
                .as_array_mut()
                .unwrap()
                .push(json!({"id":14,"user":{"login":"worker"},"body":"After launch"}));
            save("comments", comments);
            w.start();
            wait(&root, "installed receipt", || !hold.exists());
            let saved: String = db
                .query_row(
                    "SELECT review_receipt FROM landing_progress WHERE task=?1 AND status='done'",
                    [task],
                    |row| row.get(0),
                )
                .unwrap();
            assert_eq!(saved, evidence.to_string());
        }
        wait(&root, "installation", || {
            !hold.exists() && fs::read_to_string(&revision).ok() == Some(merged.clone())
        });
        assert_eq!(git(&["rev-parse", "main"]), merged);
        let requests = fs::read(root.join("sent")).unwrap();
        assert_eq!(serde_json::from_slice::<Value>(&requests).unwrap(), sent);
        let launches = fs::read_to_string(root.join("launches")).unwrap();
        assert_eq!(launches.lines().collect::<Vec<_>>(), [merged.as_str()]);
        for file in ["created", "sent", "launches"] {
            fs::remove_file(root.join(file)).unwrap();
        }
        base = merged;
    }
    assert!(
        repo.join("first").exists()
            && repo.join("web/second").exists()
            && repo.join("third").exists()
    );
    assert!(!repo.join("manual").exists());
    let view = w.show();
    helpers::check_wait(&view, "ws-first-task", "Awaiting judgement", false);
    helpers::check_repair(&w);
    let comments = view["comments"].as_array().unwrap();
    assert!(
        !comments
            .iter()
            .any(|c| c["id"].as_str().unwrap().starts_with("repair-"))
    );
}
