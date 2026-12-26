use super::*;

fn captured(case: &str) -> (Queue, Vec<String>, Lane, Value) {
    let (mut q, commits) = Queue::single(&["manual", "second+web/second", "third"], "none");
    let lane = q.publish("second", &commits[0], 7);
    q.in_ci(&lane);
    q.judge(&lane, "pass");
    screen::photos_and_link(&q.root);
    fs::write(q.root.join("output-mode"), case).unwrap();
    fs::write(q.root.join(case), "").unwrap();
    if case.starts_with("baseline-empty") {
        fs::write(q.root.join("baseline-empty"), "").unwrap();
    }
    if case == "build" {
        fs::remove_file(q.root.join("screen-ac")).unwrap();
    }
    let (merge, _) = q.merge_of(&lane);
    let photographed = format!("+{merge}:refs/pull/7/merge");
    run(&q.repo, &["push", "-q", "origin", &photographed]);
    q.w.stop();
    q.verify(&lane);
    fs::copy(q.root.join("ci"), q.root.join("paused")).unwrap();
    q.w.start();
    let screens = q.repo.join(".git/ac-screens");
    let saved = screens.join(&merge).join("screens.json");
    let invalid = screens.join(format!("{merge}.invalid.json"));
    q.wait("fixture result", || saved.exists() || invalid.exists());
    assert!(!(saved.exists() && invalid.exists()), "{case}");
    let record = if saved.exists() { saved } else { invalid };
    q.untouched();
    let result = serde_json::from_slice(&fs::read(record).unwrap()).unwrap();
    (q, commits, lane, result)
}

fn told(q: &Queue, result: &Value) -> String {
    let reason = result["reason"].as_str().unwrap();
    let kept = if reason.contains("raw output stays on this host") {
        helpers::diagnostic(&q.repo, reason)
    } else {
        String::new()
    };
    format!("{reason} {kept}")
}

#[test]
fn a_defective_candidate_is_held_and_the_next_report_is_published() {
    for (case, cause) in [
        ("noop", "index.html could not be read"),
        ("malformed", "index.html is missing its page head"),
        ("candidate-exit", "exit status: 23"),
        ("candidate-exit-ready", "exit status: 23"),
        ("candidate-exit-key", "exit status: 23"),
        ("candidate-partial", "EOF"),
        (
            "baseline-empty-rule",
            "level0 390x844-touch: no-horizontal-overflow",
        ),
        (
            "baseline-empty-candidate-invalid",
            "exited without measurements",
        ),
    ] {
        let (q, commits, _, result) = captured(case);
        assert_eq!(result["outcome"], "product observation", "{case}");
        let said = told(&q, &result);
        assert!(said.contains(cause), "{case}: {said}");
        if case.starts_with("candidate-exit") {
            assert!(q.root.join("baseline-driver").exists());
            assert!(said.contains("candidate defect"), "{case}: {said}");
        }
        q.integration("third", &commits[1], 8);
        assert!(!q.exists("SELECT 1 FROM landing_install_fence"));
        q.untouched();
    }
}

#[test]
fn an_unavailable_capture_leaves_the_decision_to_main() {
    for (case, cause) in [
        ("launch-error", "server"),
        ("baseline-exit", "Baseline capture unavailable"),
        ("baseline-empty", "Baseline capture unavailable"),
        ("idle-driver", "exited without measurements"),
    ] {
        let (q, _, _, result) = captured(case);
        assert_eq!(result["outcome"], "capture unavailable", "{case}");
        let said = told(&q, &result);
        assert!(said.contains(cause), "{case}: {said}");
        assert_eq!(result["retained"] == "before", case == "launch-error");
        q.wait("ordinary approval pending", || {
            q.exists("SELECT 1 FROM landing_checks WHERE report='ws-second-report' AND json_extract(snapshot,'$.ready')=0 AND json_extract(snapshot,'$.screens.outcome')='capture unavailable'")
        });
        q.untouched();
    }
}

#[test]
fn main_can_accept_an_unavailable_capture_whose_private_output_stays_on_the_host() {
    for (case, failed, private) in [
        (
            "partial-after-cleanup-failure",
            "Screen browser failed",
            "later browser unavailable",
        ),
        (
            "build",
            "Screen build at cargo build failed",
            "TOKEN=fixture_private_123\nfixture build unavailable: missing web dependency",
        ),
    ] {
        let (mut q, _, lane, result) = captured(case);
        screen::restore_partial_cleanup(&q.repo);
        assert_eq!(result["outcome"], "capture unavailable", "{case}");
        assert_eq!(result["retained"] == "before", case != "build");
        let said = told(&q, &result);
        assert!(private.lines().all(|line| said.contains(line)), "{said}");
        let hidden = |text: &str| private.lines().all(|line| !text.contains(line));
        let kept = format!("{failed}; raw output stays on this host as host-output-");
        let standing = |ready: bool| {
            q.wait("landing check", || {
                q.exists(&format!("SELECT 1 FROM landing_checks WHERE report='ws-second-report' AND json_extract(snapshot,'$.ready')={ready}"))
            });
            let view = q.w.show();
            assert!(hidden(&view.to_string()), "{view}");
            let mut goals = view["goals"].as_array().unwrap().iter();
            let work = goals.find_map(|goal| {
                let mut work = goal["work"].as_array().unwrap().iter();
                work.find(|work| work["task"] == lane.task())
            });
            let standing = work.unwrap()["standing"].as_str().unwrap();
            assert!(
                standing.contains(&format!("screen unavailable: {kept}")),
                "{standing}"
            );
        };
        standing(false);
        let ask = |key: &str, command: Value| q.w.apply(key, "worker-b", command);
        let basis = &crate::conversation::thread(&q.w, &lane.task())["basis"];
        let install = format!("Install {}", lane.head);
        let asked = ask(
            "accept",
            json!({"operation":"question","thread":lane.task(),"basis":basis,
            "body":"Install with the recorded screen failure?","grounds":"Only the capture environment failed.",
            "options":[install,"Hold"],"respondent":"worker-b","affects":[],"supersedes":null}),
        );
        ask(
            "accept-answer",
            json!({"operation":"answer","question":"accept","thread":lane.task(),
            "basis":asked["result"]["response_basis"],"body":install}),
        );
        q.wait("merge request", || q.sent().is_some());
        assert_eq!(q.sent().unwrap(), lane.head);
        let hold = fs::read_to_string(q.repo.join(".git/ac-landing-pending")).unwrap();
        assert!(hold.contains(&kept) && hidden(&hold), "{hold}");
        q.merged(&lane);
        q.installed();
        let receipt = format!(
            "SELECT 1 FROM workspace_comments WHERE instr(body,'Installed {}') AND instr(body,'capture unavailable') AND instr(body,'{kept}')",
            q.base
        );
        q.wait("receipt", || q.exists(&receipt));
        for line in private.lines() {
            assert!(!q.exists(&format!(
                "SELECT 1 FROM workspace_requests WHERE instr(request,'{line}')"
            )));
        }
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

const WAITS: &str = "main keeps the decision";

fn external_verdict(verdict: &str, setting: &str, outcome: &str) {
    let (mut q, commits) = Queue::single(&["manual", "first"], "none");
    let open = || rusqlite::Connection::open(q.w.store.join("journal.sqlite3")).unwrap();
    let db = open();
    q.w.stop();
    db.execute(
        "UPDATE workspace_requests SET receipt=json_set(receipt,'$.recorded_at',strftime('%Y-%m-%dT%H:%M:%fZ','now','-21 minutes')) WHERE json_extract(receipt,'$.actor')='worker-b' OR (json_extract(request,'$.command.operation')='bind' AND json_extract(request,'$.command.session')='worker-b')",
        [],
    )
    .unwrap();
    q.w.start();
    let first = q.integration("first", &commits[0], 7);
    let at = "2026-01-01T00:00:00Z";
    let mut review = first.ready();
    review["body"] = json!(format!("{}\n{verdict}", review["body"].as_str().unwrap()));
    review["performed_via_github_app"] = json!({"id":1_144_995});
    review["created_at"] = json!(at);
    review["updated_at"] = json!(at);
    match setting {
        "by hand" => review["performed_via_github_app"] = Value::Null,
        "edited" => review["updated_at"] = json!("2026-01-01T00:01:00Z"),
        _ => {}
    }
    for channel in ["reviews", "inline"] {
        let rows = if channel == setting {
            json!([{"id":77}])
        } else {
            json!([])
        };
        q.save(channel, &rows);
    }
    q.save("pr", &first.pr);
    q.ci(&first, "in_progress", Value::Null);
    if setting == "question" {
        let basis = crate::conversation::thread(&q.w, &first.task())["basis"].clone();
        q.w.apply(
            "pending-question",
            "commander",
            json!({"operation":"question","thread":first.task(),"basis":basis,"body":"Wait","options":[],"respondent":"commander","affects":[],"supersedes":null}),
        );
    }
    if matches!(setting, "awake" | "patrol") {
        helpers::main_posts(&q.w, "main-awake");
    }
    if setting == "patrol" {
        helpers::as_patrol(&db, "main-awake");
    }
    q.expose(&first, &json!([review]));
    if outcome == "changes" {
        q.repaired(&first, "External review concluded Verdict: changes");
        q.untouched();
        return;
    }
    q.in_ci(&first);
    q.verify(&first);
    if outcome == WAITS {
        q.wait(&format!("{setting} {verdict} review wait saved"), || {
            q.parked(&first)
        });
        helpers::review(&q.w, &first.task(), &first.head, None);
        q.untouched();
        return;
    }
    q.wait("stand-in merge requested", || q.sent().is_some());
    helpers::main_posts(&q.w, "main-after-merge");
    q.merged(&first);
    q.installed();
}

#[test]
fn external_verdict_stands_in_only_for_a_silent_main_on_a_routine_report() {
    for (verdict, setting, outcome) in [
        ("Verdict: merge", "patrol", "merge"),
        ("Verdict: changes", "app", "changes"),
        ("Verdict: merge", "awake", WAITS),
        ("Verdict: merge", "question", WAITS),
        ("", "app", WAITS),
        ("Verdict: merge\nVerdict: changes", "app", WAITS),
        ("Verdict: block", "app", WAITS),
        ("Verdict: merge", "by hand", WAITS),
        ("Verdict: merge", "edited", WAITS),
        ("Verdict: merge", "reviews", WAITS),
        ("Verdict: merge", "inline", WAITS),
    ] {
        external_verdict(verdict, setting, outcome);
    }
}
