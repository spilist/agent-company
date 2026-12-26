use super::*;
use std::os::unix::fs::symlink;

const HEAD: &str = "1111111111111111111111111111111111111111";
const BASE: &str = "2222222222222222222222222222222222222222";
const MERGED: &str = "3333333333333333333333333333333333333333";
const TREE: &str = "5555555555555555555555555555555555555555";
const TRIAL: &str = "4444444444444444444444444444444444444444";

fn ready_review(text: &str) -> String {
    format!("Independent review · Ready\nReviewed head: {HEAD}\nBase: {BASE}\n\n{text}")
}

fn workspace() -> Value {
    let evidence = external::snapshot(
        REPO,
        7,
        HEAD,
        BASE,
        &[json!({"id":12,"user":{"login":"spilist"},"body":ready_review("No blockers.")})],
        None,
    )
    .unwrap()
    .evidence;
    let decision = json!({"thread":"task","actor":"main","landing_review":true,"main_at_write":true,"report":"report","body":json!({"review":evidence,"verdict":"pass"}).to_string()});
    json!({
        "actor":"main", "main_brief":{"main_session":"main"},
        "threads":[{"id":"task","basis":{"task":{"report":"report"}}}],
        "journal":{"tasks":[{"id":"task","state":{"phase":"reported"},"reports":[{
            "id":"report","commit":HEAD,"gate":{"status":"pass"},"outcome":"delivered",
            "evidence":[evidence]
        }]}]},
        "questions":[], "comments":[decision]
    })
}

fn approve(view: &mut Value) {
    let install = format!("Install {HEAD}");
    view["questions"] = json!([{"id":"cq","thread":"task","actor":"main","respondent":"commander","state":"answered",
        "basis":{"task":{"report":"report"}},"options":[install,"Hold"],"answer":"yes","current":false}]);
    let decision = workspace()["comments"][0].clone();
    view["comments"] = json!([{"thread":"task","actor":"commander","id":"yes","sequence":1,"body":install},decision]);
}

fn clear(v: &Value) -> bool {
    decision(v, true)
}

fn decision(v: &Value, requested: bool) -> bool {
    let report = report(v, "task").unwrap();
    decision_for(v, "task", report, &Value::Null, requested, HEAD).unwrap()
}

#[test]
fn commander_must_approve_this_report() {
    let mut view = workspace();
    assert!(!clear(&view));
    approve(&mut view);
    // Show lists questions in asked order; the later commander answer decides.
    let mut refusal = view["questions"][0].clone();
    refusal["id"] = json!("refusal");
    refusal["answer"] = json!("no");
    view["questions"].as_array_mut().unwrap().push(refusal);
    view["comments"]
        .as_array_mut()
        .unwrap()
        .push(json!({"id":"no","thread":"task","actor":"commander","body":"Hold"}));
    assert!(!clear(&view));
    view["questions"].as_array_mut().unwrap().reverse();
    assert!(clear(&view));
    view["comments"][0]["body"] = json!("No");
    assert!(!clear(&view));
    approve(&mut view);
    view["questions"][0]["basis"]["task"]["report"] = json!("earlier");
    assert!(!clear(&view));
    approve(&mut view);
    view["questions"]
        .as_array_mut()
        .unwrap()
        .push(json!({"thread":"elsewhere",
        "affects":[{"kind":"task","id":"task"}],"current":true,"answer":null}));
    assert!(!clear(&view));
}

fn store(dir: &Path, key: &str, value: Value) {
    fs::write(dir.join(key), value.to_string()).unwrap();
}

fn push_run(sha: &str, attempt: u64, result: &str) -> Value {
    json!({"id":8,"run_attempt":attempt,"event":"push","name":"Verify","head_sha":sha,
        "head_branch":"main","status":"completed","conclusion":result})
}

fn push_jobs(sha: &str, attempt: u64) -> Value {
    json!({"total_count":1,"jobs":[{"name":"verify","run_id":8,"run_attempt":attempt,
        "head_sha":sha,"status":"completed","conclusion":"success"}]})
}

fn original_push(dir: &Path, sha: &str) {
    store(dir, "original", push_run(sha, 1, "success"));
    store(dir, "original-jobs", push_jobs(sha, 1));
}

fn fake(dir: &Path) {
    let executable = dir.join("gh");
    if !executable.is_symlink() {
        symlink(crate::process_support::fixture_binary(), executable).unwrap();
    }
    let mut pr = json!({"number":7,"state":"open","mergeable":true,"draft":false,
        "head":{"sha":HEAD,"repo":{"full_name":REPO}},
        "base":{"ref":"main","sha":BASE,"repo":{"full_name":REPO}},
        "changed_files":1,"user":{"login":"worker"}});
    store(dir, "pr", pr.clone());
    pr["merged"] = json!(true);
    pr["merge_commit_sha"] = json!(MERGED);
    store(dir, "merged", pr);
    store(
        dir,
        "commit",
        json!({"sha":MERGED,"tree":{"sha":TREE},"parents":[{"sha":BASE},{"sha":HEAD}]}),
    );
    store(
        dir,
        "files",
        json!([{"filename":"docs/Guide.md","status":"modified"}]),
    );
    store(
        dir,
        "comments",
        json!([{"id":12,"user":{"login":"spilist"},
        "body":ready_review("No blockers.")}]),
    );
    store(
        dir,
        "ci",
        json!({"workflow_runs":[{"id":9,"run_attempt":1,"created_at":"2026-12-11T00:00:00Z","event":"pull_request","name":"Verify","head_sha":HEAD,
        "status":"completed","conclusion":"success","pull_requests":[{"number":7,"head":{"sha":HEAD},"base":{"ref":"main","sha":BASE}}]}]}),
    );
    store(
        dir,
        "main",
        json!({"workflow_runs":[push_run(BASE, 1, "success")]}),
    );
    original_push(dir, BASE);
    store(
        dir,
        "jobs",
        json!({"total_count":2,"jobs":[{"name":"verify","head_sha":HEAD,"status":"completed","conclusion":"success",
        "run_id":9,"run_attempt":1,"started_at":"2026-12-11T00:00:32Z","completed_at":"2026-12-11T00:00:37Z",
        "steps":[{"name":format!("Record tree for PR #7 base {BASE} merge {TRIAL}"),"status":"completed","conclusion":"success"},
        {"name":format!("Verified tree {TREE}"),"status":"completed","conclusion":"success"}]},
        {"name":"docs","head_sha":HEAD,"status":"completed","conclusion":"success",
        "run_id":9,"run_attempt":1,"started_at":"2026-12-11T00:00:03Z","completed_at":"2026-12-11T00:00:30Z"}]}),
    );
}

fn github(executable: &Path) -> GitHub<'_> {
    GitHub {
        repository: REPO,
        executable,
    }
}

fn site() -> (tempfile::TempDir, std::path::PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    fake(dir.path());
    let gh = dir.path().join("gh");
    (dir, gh)
}

fn queued() -> crate::workspace::landing::Work {
    crate::workspace::landing::Work {
        task: "task".into(),
        report: "report".into(),
        commit: TRIAL.into(),
    }
}

fn candidate(work: &crate::workspace::landing::Work, final_check: bool) -> Integration<'_> {
    Integration {
        final_check,
        resumed: false,
        work,
        head: HEAD,
        base: BASE,
        tree: TREE,
    }
}

#[test]
fn unchanged_head_requires_the_base_tested_by_verify() {
    let mut view = workspace();
    approve(&mut view);
    for (file, pointer, value, reason) in [
        (
            "ci",
            "/workflow_runs/0/pull_requests/0/base/sha",
            json!(MERGED),
            "PR base",
        ),
        (
            "ci",
            "/workflow_runs/0/pull_requests/0/base/sha",
            Value::Null,
            "PR base",
        ),
        (
            "jobs",
            "/jobs/0/steps/0/name",
            json!(format!("Record tree for PR #7 base {MERGED} merge {TRIAL}")),
            "tested base",
        ),
        (
            "jobs",
            "/jobs/0/steps/0/name",
            json!(format!(
                "Record tree for PR #7 base {BASE} merge {}",
                "0".repeat(40)
            )),
            "tested base",
        ),
        (
            "jobs",
            "/jobs/0/steps/1/name",
            json!(format!("Verified tree {}", "5".repeat(64))),
            "unique Verified tree",
        ),
        (
            "jobs",
            "/jobs/0/steps/0/name",
            json!("Record the verified tree"),
            "tested base",
        ),
        (
            "jobs",
            "/jobs/0/steps/0/conclusion",
            json!("skipped"),
            "tested base",
        ),
        (
            "jobs",
            "/jobs/0/steps/1/status",
            json!("in_progress"),
            "unique Verified tree",
        ),
        ("jobs", "/jobs/0/run_attempt", json!(2), "successful verify"),
        (
            "ci",
            "/workflow_runs/0/run_attempt",
            json!(2),
            "successful verify",
        ),
        ("jobs", "/jobs/1/run_id", json!(8), "successful docs"),
        ("jobs", "/jobs/1/run_attempt", json!(2), "successful docs"),
        ("pr", "/base/sha", json!(MERGED), "base verified=false"),
    ] {
        let (tmp, gh) = site();
        let (dir, gh) = (tmp.path(), github(&gh));
        let hold = dir.join("hold");
        let mut data: Value = serde_json::from_slice(&fs::read(dir.join(file)).unwrap()).unwrap();
        *data.pointer_mut(pointer).unwrap() = value;
        store(dir, if file == "pr" { "moved" } else { file }, data);
        let err = attempt(&gh, &hold, "task", 7, false, || Ok(view.clone()))
            .unwrap_err()
            .to_string();
        assert!(err.contains(reason), "{pointer}: {err}");
        assert!(!hold.exists() && !dir.join("sent").exists());
    }
}

#[path = "manual_review_tests.rs"]
mod review_tests;

#[test]
fn manual_merge_stops_before_effect_and_recovers_lost_reply() {
    let (tmp, gh) = site();
    let (dir, gh) = (tmp.path(), github(&gh));
    let run = |v: &Value| attempt(&gh, &dir.join("hold"), "task", 7, true, || Ok(v.clone()));
    let mut view = workspace();
    assert!(
        run(&view)
            .unwrap_err()
            .to_string()
            .contains("decision clear=false")
    );
    approve(&mut view);
    for invalid in [
        json!([]),
        json!([{"reference":format!("https://github.com/{REPO}/pull/7#issuecomment-12"),
        "observation":format!("Reviewed head: {HEAD}, Blocker 0, answers {{}}, Base: {BASE}, review SHA256 invalid")}]),
    ] {
        let mut missing = view.clone();
        missing["journal"]["tasks"][0]["reports"][0]["evidence"] = invalid;
        let err = run(&missing).unwrap_err().to_string();
        assert!(err.contains("review evidence matches=false"), "{err}");
        assert!(!dir.join("sent").exists() && !dir.join("hold").exists());
    }
    for (key, bad) in [
        ("comments", json!([])),
        (
            "comments",
            json!([{"id":12,"user":{"login":"spilist"},
            "body":format!("Independent review · Ready\nReviewed head: {HEAD}\nBase: {BASE}\n\n**Blocker: no lock**")}]),
        ),
        ("main", json!({"workflow_runs":[{"conclusion":"failure"}]})),
        ("main", json!({"workflow_runs":[]})),
        ("files", json!([])),
    ] {
        store(dir, key, bad);
        assert!(run(&view).is_err(), "{key}");
        assert!(!dir.join("sent").exists() && !dir.join("hold").exists());
        fake(dir);
    }
    let mut jobs: Value = serde_json::from_slice(&fs::read(dir.join("jobs")).unwrap()).unwrap();
    // Keep the surviving job valid so it cannot mask the missing one.
    for job in jobs["jobs"].as_array().unwrap() {
        store(dir, "jobs", json!({"total_count":1,"jobs":[job]}));
        let err = run(&view).unwrap_err().to_string();
        assert!(err.contains("Missing job"), "{err}");
        assert!(!dir.join("sent").exists() && !dir.join("hold").exists());
    }
    jobs["jobs"][1]["started_at"] = Value::Null;
    store(dir, "jobs", jobs);
    let trial = verify(&gh, HEAD, Some((7, BASE)), &dir.join("red"))
        .unwrap()
        .unwrap();
    assert!(trial.ci.is_none());
    // Only failed jobs and their dependants ran again. The earlier docs success still counts.
    fake(dir);
    for (key, pointer) in [("ci", "/workflow_runs/0"), ("jobs", "/jobs/0")] {
        let mut data: Value = serde_json::from_slice(&fs::read(dir.join(key)).unwrap()).unwrap();
        data.pointer_mut(pointer).unwrap()["run_attempt"] = json!(2);
        store(dir, key, data);
    }
    assert!(
        verify(&gh, HEAD, Some((7, BASE)), &dir.join("red"))
            .unwrap()
            .unwrap()
            .ci
            .is_none()
    );
    fake(dir);
    let reads = std::cell::Cell::new(0);
    assert!(
        attempt(&gh, &dir.join("hold"), "task", 7, false, || {
            let mut v = view.clone();
            if reads.replace(1) == 1 {
                v["journal"]["tasks"][0]["reports"][0]["commit"] = json!(BASE);
            }
            Ok(v)
        })
        .is_err()
    );
    assert!(!dir.join("sent").exists());
    assert_eq!(run(&view).unwrap()["merged"], MERGED);
    let hold: Value = serde_json::from_slice(&fs::read(dir.join("hold")).unwrap()).unwrap();
    assert_eq!(
        hold["ci"],
        json!({"pr":7,"run":9,"queue_seconds":3,"run_seconds":34})
    );
    assert!(matching_ci(&hold, &format!("{TREE} {BASE} {HEAD}")).is_some());
    assert!(matching_ci(&hold, &format!("{MERGED} {BASE} {HEAD}")).is_none());
    let sent = fs::read_to_string(dir.join("sent")).unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(&sent).unwrap(),
        json!({"sha":HEAD,"merge_method":"merge"})
    );
    assert!(run(&view).is_err());
    assert_eq!(fs::read_to_string(dir.join("sent")).unwrap(), sent);
}

#[test]
fn unavailable_merge_confirmation_holds_the_next_invocation() {
    let (tmp, gh) = site();
    let (dir, gh) = (tmp.path(), github(&gh));
    fs::remove_file(dir.join("merged")).unwrap();
    let mut view = workspace();
    approve(&mut view);
    let hold = dir.join("hold");
    let run = || attempt(&gh, &hold, "task", 7, false, || Ok(view.clone()));
    assert!(run().is_err());
    assert!(dir.join("sent").exists());
    assert!(run().unwrap_err().to_string().contains("Landing held"));
}

#[path = "manual_push_tests.rs"]
mod push_tests;

#[test]
fn ordinary_answer_leaves_routine_and_approved_landing_clear() {
    for screen in [false, true] {
        let mut view = workspace();
        if screen {
            approve(&mut view);
        }
        let ordinary = json!({"thread":"task","respondent":"commander","state":"answered",
            "basis":{"task":{"report":"report"}},"options":["Monday","Tuesday"],"answer":"day"});
        view["questions"].as_array_mut().unwrap().push(ordinary);
        view["comments"]
            .as_array_mut()
            .unwrap()
            .push(json!({"thread":"task","actor":"commander","id":"day","body":"Monday"}));
        assert!(decision(&view, screen));
    }
}

#[path = "manual_screen_tests.rs"]
mod screen_tests;

#[path = "manual_install_tests.rs"]
mod install_tests;

#[test]
fn install_comment_requires_a_recognized_choice_and_the_same_source() {
    let mut view = workspace();
    approve(&mut view);
    view["comments"][0]["body"] = json!("Ship the version you just showed me.");
    view["comments"][0]["source"] = json!({"snapshot":"observed"});
    assert!(!clear(&view));
    view["questions"][0]["recognition"] =
        json!({"actor":"main","digest":"observed","choice":format!("Install {HEAD}")});
    assert!(clear(&view));
    view["questions"][0]["recognition"]["choice"] = json!(format!("Install {TRIAL}"));
    assert!(!clear(&view));
    view["questions"][0]["recognition"]["choice"] = json!(format!("Install {HEAD}"));
    view["comments"][0]["source"]["snapshot"] = json!("different");
    assert!(!clear(&view));
}

#[test]
fn only_the_requested_pull_request_can_trigger_repair() {
    let (tmp, gh) = site();
    let (dir, gh) = (tmp.path(), github(&gh));
    let red = dir.join("red");
    for result in ["failure", "success"] {
        store(
            dir,
            "ci",
            json!({"workflow_runs":[{"id":9,"event":"pull_request","name":"Verify",
            "head_sha":HEAD,"status":"completed","conclusion":result,
            "pull_requests":[{"number":8,"head":{"sha":HEAD},"base":{"ref":"main","sha":BASE}}]}]}),
        );
        let error = verify(&gh, HEAD, Some((7, BASE)), &red).err().unwrap();
        assert!(ci_facts(&*error).is_none(), "{result}: {error}");
    }
    store(
        dir,
        "main",
        json!({"workflow_runs":[{"id":8,"event":"push","name":"Verify",
        "head_branch":"main","head_sha":BASE,"status":"completed","conclusion":"cancelled"}]}),
    );
    let error = verify(&gh, BASE, None, &red).err().unwrap();
    assert!(ci_facts(&*error).is_none(), "{error}");
}

pub(in crate::workspace::landing) fn parked_choice(answered: bool) -> (Value, Value) {
    let mut view = workspace();
    let evidence = &mut view["journal"]["tasks"][0]["reports"][0]["evidence"];
    let check = json!({"ready":false,"review":evidence[0],"head":HEAD,"base":BASE});
    *evidence = json!([{"reference":"ac:queue","observation":"routine"}]);
    if answered {
        install_tests::main_approves(&mut view, "report");
    }
    (view, check)
}
