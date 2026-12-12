use super::*;
use std::os::unix::fs::symlink;

const HEAD: &str = "1111111111111111111111111111111111111111";
const BASE: &str = "2222222222222222222222222222222222222222";
const MERGED: &str = "3333333333333333333333333333333333333333";
const TRIAL: &str = "4444444444444444444444444444444444444444";

fn ready_review(text: &str) -> String {
    format!("Independent review · Ready\nReviewed head: {HEAD}\nBase: {BASE}\n\n{text}")
}

fn workspace() -> Value {
    let digest = crate::storage::digest(ready_review("No blockers.").as_bytes());
    json!({
        "actor":"main", "main_brief":{"main_session":"main"},
        "threads":[{"id":"task","basis":{"task":{"report":"report"}}}],
        "journal":{"tasks":[{"id":"task","state":{"phase":"reported"},"reports":[{
            "id":"report","commit":HEAD,"gate":{"status":"pass"},"outcome":"delivered",
            "evidence":[{"reference":format!("https://github.com/{REPO}/pull/7#issuecomment-12"),
                "observation":format!("Reviewed head: {HEAD}, Blocker 0, answers {{}}, review SHA256 {digest}")}]
        }]}]},
        "questions":[], "comments":[]
    })
}

fn approve(view: &mut Value) {
    let install = format!("Install {HEAD}");
    view["questions"] = json!([{"thread":"task","respondent":"commander","state":"answered",
        "basis":{"task":{"report":"report"}},"options":[install],"answer":"yes"}]);
    view["comments"] = json!([{"thread":"task","actor":"commander","id":"yes","body":install}]);
}

#[test]
fn commander_must_approve_this_report() {
    let mut view = workspace();
    let clear = |v: &Value| decision(v, "task", report(v, "task").unwrap(), true, false).unwrap();
    assert!(!clear(&view));
    approve(&mut view);
    assert!(clear(&view));
    let mut refusal = view["questions"][0].clone();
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

fn fake(dir: &Path) {
    let executable = dir.join("gh");
    if !executable.is_symlink() {
        symlink(
            concat!(env!("CARGO_MANIFEST_DIR"), "/../../target/landing-fixture"),
            executable,
        )
        .unwrap();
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
        json!({"sha":MERGED,"parents":[{"sha":BASE},{"sha":HEAD}]}),
    );
    store(
        dir,
        "files",
        json!([{"filename":"docs/Guide.md","previous_filename":"web/page.svelte"}]),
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
        json!({"workflow_runs":[{"id":9,"event":"pull_request","name":"Verify","head_sha":HEAD,
        "status":"completed","conclusion":"success","pull_requests":[{"number":7,"head":{"sha":HEAD},"base":{"ref":"main","sha":BASE}}]}]}),
    );
    store(
        dir,
        "main",
        json!({"workflow_runs":[{"id":8,"event":"push","name":"Verify","head_sha":BASE,
        "head_branch":"main","status":"completed","conclusion":"success"}]}),
    );
    store(
        dir,
        "jobs",
        json!({"total_count":2,"jobs":[{"name":"verify","head_sha":HEAD,"conclusion":"success",
        "steps":[{"name":format!("Record tree for PR #7 base {BASE} merge {TRIAL}"),"conclusion":"success"}]},
        {"name":"docs","head_sha":HEAD,"conclusion":"success"}]}),
    );
    store(
        dir,
        "push",
        json!({"total_count":1,"jobs":[{"name":"verify","head_sha":BASE,"conclusion":"success"}]}),
    );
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
            json!("Record the verified tree"),
            "tested base",
        ),
        (
            "jobs",
            "/jobs/0/steps/0/conclusion",
            json!("skipped"),
            "tested base",
        ),
        ("pr", "/base/sha", json!(MERGED), "base verified=false"),
    ] {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        fake(dir);
        let gh = GitHub {
            repository: REPO,
            executable: &dir.join("gh"),
        };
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

#[test]
fn wording_edits_refresh_the_receipt_without_replacing_approval() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    fake(dir);
    let gh = GitHub {
        repository: REPO,
        executable: &dir.join("gh"),
    };
    let mut view = workspace();
    approve(&mut view);
    let hold = dir.join("hold");
    let final_body = ready_review("Final revision.");
    let first = std::cell::Cell::new(true);
    let result = attempt(&gh, &hold, "task", 7, true, || {
        let body = if first.replace(false) {
            ready_review("First revision.")
        } else {
            final_body.clone()
        };
        store(
            dir,
            "comments",
            json!([{"id":12,"user":{"login":"spilist"},"body":body}]),
        );
        Ok(view.clone())
    })
    .unwrap();
    let saved: Value = serde_json::from_slice(&fs::read(&hold).unwrap()).unwrap();
    assert_eq!(saved["report"], "report");
    assert_eq!(saved["review"], result["review"]);
    let digest = crate::storage::digest(final_body.as_bytes());
    assert_eq!(
        saved["review"]["observation"],
        format!("Reviewed head: {HEAD}, Blocker 0, answers {{}}, review SHA256 {digest}")
    );
    assert_eq!(result["merged"], MERGED);
    let sent: Value = serde_json::from_slice(&fs::read(dir.join("sent")).unwrap()).unwrap();
    assert_eq!(sent, json!({"sha":HEAD,"merge_method":"merge"}));
}

#[test]
fn changed_review_during_final_workspace_read_stops_before_reservation() {
    let ready = ready_review("Clear.");
    let mismatch = "review evidence matches=false";
    for (id, body, answered, reason) in [
        (12, ready.replace("Ready", "Draft"), false, "No complete"),
        (12, ready.replace(HEAD, MERGED), false, "No complete"),
        (12, ready.replace(BASE, MERGED), false, "No complete"),
        (14, ready.clone(), false, mismatch),
        (12, ready_review("**Blocker:** open"), false, "Blocker 1"),
        (12, ready_review("**Blocker:** new"), true, mismatch),
    ] {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        fake(dir);
        let gh = GitHub {
            repository: REPO,
            executable: &dir.join("gh"),
        };
        let mut view = workspace();
        approve(&mut view);
        let mut comments = vec![json!({"id":id,"user":{"login":"spilist"},"body":body,
            "updated_at":"2026-12-12T06:29:47Z"})];
        if answered {
            comments.push(
                json!({"id":13,"user":{"login":"worker"},"created_at":"2026-12-12T06:30:00Z",
                "body":"External answered: #1 fresh evidence"}),
            );
            store(dir, "comments", json!(comments));
            let second = receipt(&gh, 7, HEAD, &pull(&gh, 7, HEAD).unwrap()).unwrap();
            view["journal"]["tasks"][0]["reports"][0]["evidence"]
                .as_array_mut()
                .unwrap()
                .push(second);
            fake(dir);
        }
        let hold = dir.join("hold");
        let read_once = std::cell::Cell::new(false);
        let result = attempt(&gh, &hold, "task", 7, false, || {
            if read_once.replace(true) {
                store(dir, "comments", json!(comments));
            }
            Ok(view.clone())
        });
        let err = result.unwrap_err().to_string();
        assert!(err.contains(reason), "{err}");
        assert!(!hold.exists() && !dir.join("sent").exists());
    }
}

#[test]
fn manual_merge_stops_before_effect_and_recovers_lost_reply() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let gh = GitHub {
        repository: REPO,
        executable: &dir.join("gh"),
    };
    let run = |v: &Value| attempt(&gh, &dir.join("hold"), "task", 7, false, || Ok(v.clone()));
    let mut view = workspace();
    fake(dir);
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
        "observation":format!("Reviewed head: {HEAD}, Blocker 0, answers {{}}, review SHA256 invalid")}]),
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
        (
            "jobs",
            json!({"total_count":1,"jobs":[{"name":"verify","head_sha":HEAD,"conclusion":"success"}]}),
        ),
        (
            "jobs",
            json!({"total_count":1,"jobs":[{"name":"other","head_sha":HEAD,"conclusion":"success"}]}),
        ),
        ("files", json!([])),
    ] {
        store(dir, key, bad);
        assert!(run(&view).is_err(), "{key}");
        assert!(!dir.join("sent").exists() && !dir.join("hold").exists());
        fake(dir);
    }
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
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    fake(dir);
    fs::remove_file(dir.join("merged")).unwrap();
    let gh = GitHub {
        repository: REPO,
        executable: &dir.join("gh"),
    };
    let mut view = workspace();
    approve(&mut view);
    let hold = dir.join("hold");
    let run = || attempt(&gh, &hold, "task", 7, false, || Ok(view.clone()));
    assert!(run().is_err());
    assert!(dir.join("sent").exists());
    assert!(run().unwrap_err().to_string().contains("Landing held"));
}

#[test]
fn red_main_survives_a_green_rerun_until_human_clearance() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    fake(dir);
    let gh = GitHub {
        repository: REPO,
        executable: &dir.join("gh"),
    };
    let hold = dir.join("hold");
    store(dir, "hold", json!({"pr":7,"head":HEAD,"base":BASE}));
    store(dir, "sent", json!({}));
    let push = |result: &str| {
        store(
            dir,
            "main",
            json!({"workflow_runs":[{"id":8,"event":"push","name":"Verify","head_sha":MERGED,
        "head_branch":"main","status":"completed","conclusion":result}]}),
        )
    };
    let stale = check_merged(&gh, &hold).unwrap_err().to_string();
    assert!(stale.contains(&format!("No matching Verify push run for {MERGED}")));
    assert!(stale.contains(BASE) && !stale.contains("success"));
    store(dir, "main", json!({"workflow_runs":[]}));
    assert!(
        check_merged(&gh, &hold)
            .unwrap_err()
            .to_string()
            .contains("No Verify push run found")
    );
    store(
        dir,
        "main",
        json!({"workflow_runs":[{"event":"push","name":"Verify","head_sha":MERGED,
        "head_branch":"main","status":"in_progress","conclusion":null}]}),
    );
    let waiting = check_merged(&gh, &hold).unwrap_err().to_string();
    assert!(waiting.contains(MERGED) && waiting.contains("in_progress"));
    assert!(hold.exists() && !hold.with_extension("red").exists());
    push("failure");
    assert!(check_merged(&gh, &hold).is_err());
    push("success");
    store(
        dir,
        "push",
        json!({"total_count":1,"jobs":[{"name":"verify","head_sha":MERGED,"conclusion":"success"}]}),
    );
    assert!(
        check_merged(&gh, &hold)
            .unwrap_err()
            .to_string()
            .contains("Human clearance")
    );
    fs::remove_file(hold.with_extension("red")).unwrap();
    assert_eq!(check_merged(&gh, &hold).unwrap()["merged"], MERGED);
    store(
        dir,
        "commit",
        json!({"sha":MERGED,"parents":[{"sha":HEAD},{"sha":BASE}]}),
    );
    assert!(
        check_merged(&gh, &hold)
            .unwrap_err()
            .to_string()
            .contains("Merge parents")
    );
}

#[test]
fn edited_review_requires_fresh_matching_answers() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    fake(dir);
    let gh = GitHub {
        repository: REPO,
        executable: &dir.join("gh"),
    };
    let read = || receipt(&gh, 7, HEAD, &pull(&gh, 7, HEAD).unwrap());
    let submit = |body: &str, posted: &str, answer: &str| {
        store(
            dir,
            "comments",
            json!([
            {"id":12,"user":{"login":"spilist"},"body":ready_review(body),"updated_at":"2026-12-11T23:57:09Z"},
            {"id":13,"user":{"login":"worker"},"created_at":posted,"body":format!("External answered: #1 {answer}")}]),
        );
    };
    let later = "2026-12-11T23:58:00Z";
    submit("**Blocker: first**", later, "evidence");
    let mut view = workspace();
    approve(&mut view);
    view["journal"]["tasks"][0]["reports"][0]["evidence"] = json!([read().unwrap()]);
    let run = || attempt(&gh, &dir.join("hold"), "task", 7, true, || Ok(view.clone()));
    let edited = "**Blocker: first**\nAdditional context.";
    submit(edited, "2026-12-11T23:55:54Z", "evidence");
    assert!(run().unwrap_err().to_string().contains("0 answered"));
    submit(edited, later, "different answer");
    let err = run().unwrap_err().to_string();
    assert!(err.contains("review evidence matches=false"), "{err}");
    assert!(!dir.join("sent").exists() && !dir.join("hold").exists());
    submit(edited, later, "evidence");
    let refreshed = read().unwrap();
    assert_eq!(run().unwrap()["review"], refreshed);
}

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
        assert!(decision(&view, "task", report(&view, "task").unwrap(), screen, false).unwrap());
    }
}
