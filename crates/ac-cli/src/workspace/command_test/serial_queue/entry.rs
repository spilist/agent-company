use super::*;

#[test]
fn missing_candidate_index_after_success() {
    probe("missing");
}
#[test]
fn old_index_from_previous_revision() {
    probe("noop");
}
#[test]
fn malformed_candidate_index_after_success() {
    probe("malformed");
}
#[test]
fn unavailable_browser_keeps_decision() {
    probe("environment");
}
#[test]
fn unusable_baseline_with_valid_candidate_is_unavailable() {
    probe("baseline-empty");
}
#[test]
fn candidate_rule_failure_survives_unusable_baseline() {
    probe("baseline-empty-rule");
}
#[test]
fn invalid_candidate_is_preserved_after_unusable_baseline() {
    probe("baseline-empty-candidate-invalid");
}
#[test]
fn driver_that_never_starts_is_unavailable_on_both_sides() {
    probe("idle-driver");
}
#[test]
fn candidate_driver_that_never_starts_is_unavailable() {
    probe("idle-driver-after");
}
#[test]
fn candidate_server_exit_holds_after_baseline_capture() {
    probe("candidate-exit");
}
#[test]
fn candidate_server_exit_after_readiness_holds() {
    probe("candidate-exit-ready");
}
#[test]
fn candidate_server_exit_before_the_key_read_holds() {
    probe("candidate-exit-key");
}
#[test]
fn candidate_partial_measurements_hold() {
    probe("candidate-partial");
}
#[test]
fn baseline_server_exit_allows_decision() {
    probe("baseline-exit");
}
#[test]
fn candidate_server_launch_error_allows_decision() {
    probe("launch-error");
}
#[test]
fn two_fresh_captures_can_still_merge() {
    probe("good");
}
fn probe(case: &str) {
    let (mut w, reports) = setup(&["manual", "second", "third"]);
    let root = w.directory.path().canonicalize().unwrap();
    let repo = root.join("builtin-checkout");
    let git = |args: &[&str]| run(&repo, args);
    let base = git(&["rev-parse", "main"]);
    let save = |name: &str, v: Value| {
        fs::write(root.join("tmp"), v.to_string()).unwrap();
        fs::rename(root.join("tmp"), root.join(name)).unwrap();
    };
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    let exists = |sql: &str| db.prepare(sql).unwrap().exists([]).unwrap();
    let posts = || {
        serde_json::Deserializer::from_slice(&fs::read(root.join("created")).unwrap_or_default())
            .into_iter::<Value>()
            .collect::<Result<Vec<_>, _>>()
            .unwrap()
    };
    let sent = root.join("sent");
    let hold = repo.join(".git/ac-landing-pending");
    let publication = |i: usize| {
        wait(&root, "published", || posts().len() > i);
        assert_eq!(posts().len(), i + 1);
        let branch = posts()[i]["head"].as_str().unwrap().to_string();
        let head = git(&["rev-parse", &format!("origin/{branch}")]);
        assert_eq!(
            git(&["show", "-s", "--format=%P", &head]),
            format!("{} {}", base, reports[i])
        );
        let owner = json!({"full_name":"spilist/agent-company"});
        json!({"number":7+i,"node_id":format!("pr-{i}"),"state":"open","mergeable":true,"draft":false,
            "head":{"ref":branch,"sha":head,"repo":owner},"base":{"ref":"main","sha":base,"repo":owner},
            "changed_files":1,"user":{"login":"worker"}})
    };
    let expose = |pr: &Value, file: &str, changed: bool| {
        let head = pr["head"]["sha"].as_str().unwrap();
        save("pr", pr.clone());
        save("files", json!([{"filename":file,"status":"added"}]));
        let mut comments = json!([{"id":12,"user":{"login":"spilist"},
            "body":format!("Independent review · Ready\nReviewed head: {head}\nBase: {base}\n\nNo blockers.")}]);
        if changed {
            comments
                .as_array_mut()
                .unwrap()
                .push(json!({"id":13,"user":{"login":"worker"},"body":"New evidence"}));
        }
        save("comments", comments);
        helpers::running(save, head, pr, "in_progress");
        save(pr["head"]["ref"].as_str().unwrap(), pr.clone());
    };
    helpers::green(save, &base);
    let first = publication(0);
    let head = first["head"]["sha"].as_str().unwrap();
    w.stop();
    expose(&first, "web/second", false);
    w.start();
    wait(&root, "first CI", || helpers::pending(&root, head) > 0);
    let name = "ws-second-task";
    let id = "ws-second-report";
    let receipt = helpers::review(&w, name, head, None);
    helpers::judge(&w, name, id, "pass", &receipt);
    screen::photos_and_link(&root);
    fs::write(root.join("output-mode"), case).unwrap();
    if case.starts_with("baseline-empty") {
        fs::write(root.join("baseline-empty"), "").unwrap();
        if case != "baseline-empty" {
            fs::write(root.join(case), "").unwrap();
        }
    }
    if case.starts_with("idle-driver") {
        fs::write(root.join(case), "").unwrap();
    }
    if case == "environment" {
        fs::write(root.join("pause-driver"), "").unwrap();
    }
    let tree = git(&["rev-parse", &format!("{head}^{{tree}}")]);
    let merged = git(&["commit-tree", &tree, "-p", &base, "-p", head, "-m", "merge"]);
    git(&["push", "origin", &format!("+{merged}:refs/pull/7/merge")]);
    let stamp = json!({"workflow_runs":[{"id":9,"run_attempt":1,"event":"pull_request","name":"Verify","head_sha":head,
            "status":"completed","conclusion":"success","pull_requests":[first]}]});
    save("paused", stamp.clone());
    save(
        "jobs",
        json!({"total_count":3,"jobs":[{"name":"verify","run_id":9,"run_attempt":1,"head_sha":head,"status":"completed","conclusion":"success",
            "steps":[{"name":format!("Record tree for PR #7 base {base} merge {merged}"),"status":"completed","conclusion":"success"},
            {"name":format!("Verified tree {tree}"),"status":"completed","conclusion":"success"}]},
            {"name":"docs","run_id":9,"run_attempt":1,"head_sha":head,"status":"completed","conclusion":"success"},{"name":"web","run_id":9,"run_attempt":1,"head_sha":head,"status":"completed","conclusion":"success"}]}),
    );
    let screens = repo.join(".git/ac-screens");
    let saved = screens.join(&merged).join("screens.json");
    let invalid = screens.join(format!("{merged}.invalid.json"));
    save("ci", stamp);
    wait(&root, "fixture result", || {
        saved.exists() || invalid.exists()
    });
    let prior = fs::read_to_string(root.join("prior-index")).unwrap();
    if invalid.exists() {
        let reason: Value = serde_json::from_slice(&fs::read(&invalid).unwrap()).unwrap();
        assert!(!sent.exists() && !hold.exists() && !saved.exists());
        if case.starts_with("candidate-exit") {
            assert!(root.join("baseline-driver").exists());
            let reason = reason["reason"].as_str().unwrap();
            assert!(
                reason.contains("server") && reason.contains("candidate defect"),
                "{reason}"
            );
            assert!(screen::diagnostic(&repo, reason).contains("exit status: 23"));
        } else if case == "baseline-empty-rule" {
            assert!(
                reason["reason"]
                    .as_str()
                    .unwrap()
                    .contains("level0 390x844-touch: no-horizontal-overflow"),
                "{reason}"
            );
        } else if case == "candidate-partial" {
            let reason = reason["reason"].as_str().unwrap();
            assert!(
                screen::diagnostic(&repo, reason).contains("EOF"),
                "{reason}"
            );
        } else if case != "baseline-empty-candidate-invalid" {
            assert!(
                reason["reason"].as_str().unwrap().contains("index.html"),
                "{reason}"
            );
        }
        publication(1);
        assert!(!exists("SELECT 1 FROM landing_install_fence"));
        eprintln!(
            "entry {case}: preceding file={prior}, confirmed invalid, no merge, next independent PR published"
        );
        assert!(matches!(
            case,
            "candidate-exit"
                | "candidate-exit-ready"
                | "candidate-exit-key"
                | "candidate-partial"
                | "noop"
                | "missing"
                | "malformed"
                | "baseline-empty-rule"
                | "baseline-empty-candidate-invalid"
        ));
        return;
    }
    let result: Value = serde_json::from_slice(&fs::read(saved).unwrap()).unwrap();
    if result["outcome"] == "capture unavailable" {
        wait(&root, "ordinary approval pending", || {
            exists(
                "SELECT 1 FROM landing_checks WHERE report='ws-second-report' AND json_extract(snapshot,'$.ready')=0 AND json_extract(snapshot,'$.screens.outcome')='capture unavailable'",
            )
        });
        assert!(!sent.exists() && !hold.exists());
        eprintln!(
            "entry {case}: preceding file={prior}, approval available, reason={}",
            result["reason"]
        );
        assert!(
            matches!(
                case,
                "baseline-exit"
                    | "launch-error"
                    | "environment"
                    | "baseline-empty"
                    | "idle-driver"
                    | "idle-driver-after"
            ),
            "known candidate defect cannot be classified as capture downtime"
        );
        let reason = result["reason"].as_str().unwrap();
        assert!(match case {
            "environment" => super::screen::diagnostic(&repo, reason).contains("@playwright/test"),
            "launch-error" => reason.contains("server") && result["retained"] == "before",
            "baseline-exit" | "baseline-empty" => reason.contains("Baseline capture unavailable"),
            _ => super::screen::diagnostic(&repo, reason).contains("exited without measurements"),
        });
    } else {
        assert_eq!(result["outcome"], "no visible change");
        assert_eq!(result["photos"].as_array().unwrap().len(), 12);
        wait(&root, "captured routine merge request", || sent.exists());
        eprintln!(
            "entry {case}: preceding file={prior}, 12 identical pairs, automatic routine merge PUT"
        );
        assert_eq!(
            case, "good",
            "earlier index must not stand in for missing candidate output"
        );
    }
}

#[test]
fn the_fifth_queued_report_of_a_goal_names_its_judge_not_its_reporter() {
    let (mut w, _) = review_wait::setup_with(&["first"], true, "none");
    let repo = w.directory.path().join("builtin-checkout");
    let task_of = |view: &Value, id: &str| -> Value {
        let mut tasks = view["journal"]["tasks"].as_array().unwrap().iter();
        tasks.find(|t| t["id"] == id).unwrap().clone()
    };
    let mission = task_of(&w.show(), "ws-first-task")["mission"].clone();
    let mut last = String::new();
    for n in 2..=5 {
        let view = w.show();
        let mut threads = view["threads"].as_array().unwrap().iter();
        let basis = threads.find(|t| t["id"] == "ws-first-task").unwrap()["basis"].clone();
        let made = w.apply(&format!("make-{n}"), "commander", json!({"operation":"work","thread":"ws-first-task","basis":basis,"mission":mission,"mission_revision":1,"title":format!("Queued {n}"),"requirements":"Land the change","consumer":"commander","session":"worker-a"}));
        last = made["result"]["object"].as_str().unwrap().to_owned();
        w.apply(
            &format!("take-{n}"),
            "worker-a",
            json!({"operation":"take","task":last,"expected":w.basis_for(&last)}),
        );
        let commit = run(
            &repo,
            &["commit-tree", "main^{tree}", "-p", "main", "-m", &last],
        );
        w.apply(&format!("report-{n}"), "worker-a", json!({"operation":"report","task":last,"expected":w.basis_for(&last),"sortie":format!("ws-take-{n}"),"summary":"Done","commit":commit,"gate":{"status":"pass","observation":"Verified locally"},"evidence":[{"reference":"ac:queue","observation":"routine"}]}));
    }
    let of = |rows: &Value| {
        let mut rows = rows.as_array().unwrap().iter();
        rows.find(|r| r["task"] == last)
            .cloned()
            .unwrap_or_default()
    };
    wait(w.directory.path(), "the fifth report in the queue", || {
        of(&w.show()["home"]["blocked"])["state"] == "queued"
    });
    let view = w.show();
    let reports = task_of(&view, &last)["reports"].clone();
    assert_eq!(reports[0]["actor"], "worker-a");
    let mut goals = view["goals"].as_array().unwrap().iter();
    let goal = goals.find(|g| g["mission"] == mission).unwrap();
    assert_eq!(goal["pulse"]["turns"].as_array().unwrap().len(), 4);
    assert!(of(&goal["pulse"]["turns"]).is_null(), "{goal}");
    assert_eq!(of(&goal["work"])["queued"], true);
    assert_eq!(of(&goal["work"])["holder"]["who"], "commander");
    assert_eq!(of(&view["home"]["blocked"])["who"], "commander");
    w.stop();
}
