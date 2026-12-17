use super::*;
use std::fs;

const HEAD: &str = "1111111111111111111111111111111111111111";
const BASE: &str = "2222222222222222222222222222222222222222";
const CANDIDATE: &str = "3333333333333333333333333333333333333333";

fn provider(dir: &Path) -> std::path::PathBuf {
    let script = dir.join("provider");
    crate::process_support::fixture(&script, "case-unit");
    script
}

fn work() -> Work {
    Work {
        task: "task".into(),
        report: "report".into(),
        commit: HEAD.into(),
    }
}

fn action(dir: &Path, provider: &Path) -> String {
    pass(dir, provider, &work(), Some(CANDIDATE), false).unwrap()["action"]
        .as_str()
        .unwrap()
        .to_owned()
}

fn recover_failed_merge(dir: &Path, provider: &Path, fault: &str) -> String {
    fs::write(dir.join(fault), "").unwrap();
    let error = pass(dir, provider, &work(), Some(CANDIDATE), false).unwrap_err();
    let state: Value =
        serde_json::from_slice(&fs::read(dir.join("landing-state")).unwrap()).unwrap();
    match fault {
        "move-base" => assert_eq!(state["base"], "4".repeat(40), "{error}"),
        "lose-response" => assert_eq!(state["merged_commit"], CANDIDATE, "{error}"),
        _ => panic!("unknown merge fault"),
    }
    action(dir, provider)
}

#[test]
fn a_forked_descriptor_does_not_extend_the_previous_pass() {
    let dir = tempfile::tempdir().unwrap();
    let first = lock(dir.path()).unwrap();
    // Like a child between fork and exec, this descriptor shares the lock.
    let _inherited = first.0.try_clone().unwrap();
    assert!(lock(dir.path()).is_err());
    drop(first);
    let _next = lock(dir.path()).unwrap();
}

#[test]
fn review_replay_rejects_worker_comments_changed_verdicts_and_mismatched_receipts() {
    use crate::{storage, workspace::store};

    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let apply = |key: &str, command: Value| {
        let request =
            serde_json::from_value(json!({"actor":"commander","key":key,"command":command}))
                .unwrap();
        store::apply(root, &request, "authenticated_workspace").unwrap();
    };
    apply(
        "register",
        json!({"operation":"register","session":"former","engine":"codex","provider_session":"fixture","label":"Former"}),
    );
    apply(
        "open",
        json!({"operation":"open","title":"Review","body":"Check","requirements":"Check","session":"former","consumer":"commander"}),
    );
    let work = Work {
        task: "ws-open-task".into(),
        ..work()
    };
    let db = storage::database(&root.join("journal.sqlite3")).unwrap();
    let snapshot: String = db
        .query_row(
            "SELECT digest FROM workspace_comments WHERE id='open'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    let source = json!({"session":"ac.workspace","event":"open","snapshot":snapshot});
    let post = |actor: &str, detail: &str, verdict: &str| {
        repair::review_comment(
            &db,
            root,
            actor,
            &work,
            &json!({"review_detail":detail,"review":verdict}),
        )
    };
    // A participant can submit the exact key and text before becoming main.
    post("former", "worker text", "pass").unwrap();
    apply(
        "main",
        json!({"operation":"commission","role":"main","sessions":["former"],"scope":{"kind":"company"},"capabilities":["manage"],"source":source,"reason":"Fixture"}),
    );
    apply(
        "bind",
        json!({"operation":"bind","commission":"main","generation":0,"session":"former","reason":"Fixture","evidence":[{"reference":"fixture","observation":"Registered"}]}),
    );
    apply(
        "question",
        json!({"operation":"comment","thread":work.task,"body":"What happened?"}),
    );
    apply(
        "peer",
        json!({"operation":"register","session":"peer","engine":"codex","provider_session":"peer-session","label":"Peer"}),
    );
    apply(
        "other",
        json!({"operation":"open","title":"Other","body":"Check","requirements":"Check","session":"peer","consumer":"commander"}),
    );
    let other = Work {
        task: "ws-other-task".into(),
        ..work.clone()
    };
    let counts = || {
        let threads = crate::workspace::threads::all(&db).unwrap();
        let projection = crate::workspace::delivery::project(&db, None, &threads).unwrap();
        let count = |name: &str| {
            projection
                .pending
                .iter()
                .find(|p| p.thread == other.task && p.session == name)
                .map_or(0, |p| p.count)
        };
        (count("former"), count("peer"))
    };
    let before = counts();
    let request = |discussion: &str, records: Value| {
        let receipt = external::Receipt {
            evidence: json!({"reference":"review","observation":discussion}),
        };
        let (verdict, detail) =
            receipt.verdict(&json!({"comments":records}), &other.task, &other.report);
        assert_eq!(verdict, "unknown");
        let observed = json!({"review_request":detail});
        repair::review_comment(&db, root, "former", &other, &observed).unwrap();
        detail
    };
    let text = request("A", json!([]));
    let after = counts();
    let (id, digest): (String, String) = db
        .query_row(
            "SELECT id,digest FROM workspace_comments WHERE body=?1",
            [&text],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    let ack=serde_json::from_value(json!({"key":"notice-ack","actor":"former","command":{"operation":"acknowledge","thread":other.task,"comment":id,"digest":digest}})).unwrap();
    store::apply(root, &ack, "authenticated_workspace").unwrap();
    assert_eq!((after, counts()), ((before.0 + 1, before.1), before));
    let unknown = json!([{"thread":other.task,"report":other.report,"landing_review":true,"main_at_write":true,"sequence":42,
        "body":json!({"verdict":"unknown","review":{"reference":"review","observation":"B"}}).to_string()}]);
    request("B", json!([]));
    request("A", unknown.clone());
    request("A", unknown);
    assert_eq!(counts(), (before.0 + 2, before.1));
    // A busy main can decide from the board before its next typed delivery.
    // Keep the other discussion and the conversation history, even across a new poll.
    db.execute_batch("SAVEPOINT decision").unwrap();
    let decision = |key: &str, verdict: &str, report: &str, main: bool, discussion: &str| {
        let body =
            json!({"review":{"reference":"review","observation":discussion},"verdict":verdict});
        db.execute(
            "INSERT INTO workspace_comments(id,thread,actor,body,recorded_at,source,digest,report)
             SELECT ?1,thread,'former',?2,recorded_at,json_set(source,'$.kind','landing_review','$.record.main',json(?3)),digest,?4
             FROM workspace_comments WHERE id='other'",
            rusqlite::params![key,body.to_string(),main.to_string(),report],
        ).unwrap();
    };
    let selected = || crate::workspace::delivery::selected_ids(&db, &other.task, "former");
    let fresh = |discussion: &str, at: i64| {
        let latest = json!([{"thread":other.task,"report":other.report,"landing_review":true,"main_at_write":true,"sequence":at}]);
        let text = request(discussion, latest);
        format!("review-needed-{}", storage::digest(text.as_bytes()))
    };
    let initial = selected();
    let [b, a] = initial.as_slice() else {
        panic!("{initial:?}")
    };
    decision("other-report", "pass", "unrelated", true, "B");
    decision("worker-pass", "pass", &other.report, false, "B");
    assert_eq!(selected(), initial);
    decision("main-pass", "pass", &other.report, true, "B");
    assert_eq!(selected().as_slice(), std::slice::from_ref(a));
    db.execute_batch("INSERT INTO workspace_amendments(id,comment,body,recorded_at,source,digest)
        SELECT 'edit-pass',id,body,recorded_at,source,digest FROM workspace_comments WHERE id='main-pass'").unwrap();
    assert_eq!(selected(), initial);
    decision("uncertain", "unknown", &other.report, true, "B");
    assert_eq!(selected(), initial);
    decision("blocked", "blocker", &other.report, true, "B");
    let c = fresh("C", db.last_insert_rowid());
    assert_eq!(selected(), [a.clone(), c]);
    decision("new-pass", "pass", &other.report, true, "C");
    let at = db.last_insert_rowid();
    assert_eq!(selected().as_slice(), std::slice::from_ref(a));
    let restored = fresh("B", at);
    assert_ne!(&restored, b);
    assert_eq!(selected(), [a.clone(), restored]);
    db.execute_batch("ROLLBACK TO decision; RELEASE decision")
        .unwrap();
    post("former", "main text", "pass").unwrap();
    assert!(
        crate::workspace::owed::all(&db)
            .unwrap()
            .iter()
            .any(|r| r.comment == "question")
    );
    for result in [
        post("former", "worker text", "pass"),
        post("successor", "worker text", "pass"),
        post("successor", "main text", "blocker"),
    ] {
        assert_eq!(result.unwrap_err().to_string(), storage::DIFFERENT_INPUT);
    }
    post("successor", "main text", "pass").unwrap();
    let key: String = db
        .query_row(
            "SELECT id FROM workspace_comments WHERE body LIKE '%main text'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    let delete = "DELETE FROM workspace_comments WHERE id=?1";
    let mutations: &[&[&str]] = &[
        &[
            "UPDATE workspace_requests SET receipt=json_set(receipt,'$.result.thread','other') WHERE key=?1",
        ],
        &["UPDATE workspace_comments SET body='other' WHERE id=?1"],
        &["UPDATE workspace_comments SET thread='other' WHERE id=?1"],
        &["DELETE FROM workspace_requests WHERE key=?1"],
        &[delete],
        &[
            delete,
            "UPDATE workspace_requests SET receipt='{}' WHERE key=?1",
        ],
    ];
    for changes in mutations {
        db.execute_batch("SAVEPOINT damage").unwrap();
        for statement in *changes {
            assert_eq!(db.execute(statement, [&key]).unwrap(), 1);
        }
        for main in ["former", "successor"] {
            assert_eq!(
                post(main, "main text", "pass").unwrap_err().to_string(),
                storage::DIFFERENT_INPUT,
                "{main} {changes:?}"
            );
        }
        db.execute_batch("ROLLBACK TO damage; RELEASE damage")
            .unwrap();
    }
    let amendment = serde_json::from_value(json!({"key":"edit","actor":"former","command":{
        "operation":"amend","thread":work.task,"comment":key,"body":"Clarified"}}))
    .unwrap();
    store::apply(root, &amendment, "authenticated_workspace").unwrap();
    post("successor", "main text", "pass").unwrap();
    assert_eq!(
        crate::workspace::amendments::latest(&db, &key)
            .unwrap()
            .unwrap()
            .body,
        "Clarified"
    );
}

#[test]
fn opens_tests_exact_integration_then_merges_and_installs() {
    let dir = tempfile::tempdir().unwrap();
    let provider = provider(dir.path());
    for expected in ["open", "merge", "install", "done"] {
        assert_eq!(
            pass(dir.path(), &provider, &work(), Some(CANDIDATE), false).unwrap()["action"],
            expected
        );
    }
    let state: Value =
        serde_json::from_slice(&fs::read(dir.path().join("landing-state")).unwrap()).unwrap();
    assert_eq!(state["installed_commit"], CANDIDATE);
}

#[test]
fn stale_ci_waits_and_current_failure_requests_rework() {
    let dir = tempfile::tempdir().unwrap();
    let provider = provider(dir.path());
    pass(dir.path(), &provider, &work(), Some(CANDIDATE), false).unwrap();
    let path = dir.path().join("landing-state");
    let mut state: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    state["tested_base"] = json!(HEAD);
    fs::write(&path, serde_json::to_vec(&state).unwrap()).unwrap();
    assert_eq!(action(dir.path(), &provider), "wait");
    state["tested_base"] = json!(BASE);
    state["ci"] = json!("failure");
    fs::write(&path, serde_json::to_vec(&state).unwrap()).unwrap();
    assert_eq!(action(dir.path(), &provider), "retry");
    state["ci"] = json!("pending");
    state["conflict"] = json!(true);
    fs::write(&path, serde_json::to_vec(&state).unwrap()).unwrap();
    assert_eq!(action(dir.path(), &provider), "retry");
}

#[test]
fn lost_merge_response_recovers_by_observing_the_committed_effect() {
    let dir = tempfile::tempdir().unwrap();
    let provider = provider(dir.path());
    pass(dir.path(), &provider, &work(), Some(CANDIDATE), false).unwrap();
    assert_eq!(
        recover_failed_merge(dir.path(), &provider, "lose-response"),
        "install"
    );
    assert_eq!(
        pass(dir.path(), &provider, &work(), Some(CANDIDATE), false).unwrap()["action"],
        "done"
    );
}

#[test]
fn base_movement_at_merge_is_refused_and_ci_becomes_stale() {
    let dir = tempfile::tempdir().unwrap();
    let provider = provider(dir.path());
    pass(dir.path(), &provider, &work(), Some(CANDIDATE), false).unwrap();
    assert_eq!(
        recover_failed_merge(dir.path(), &provider, "move-base"),
        "wait"
    );
}

#[test]
fn unprotected_external_queue_activity_is_not_adopted() {
    let dir = tempfile::tempdir().unwrap();
    let script = provider(dir.path());
    for state in ["queued", "merged", "failed"] {
        let observation = json!({"mode":"queue","exists":true,"head":HEAD,"base":BASE,"tested_head":null,"tested_base":null,"tested_merge":null,"ci":null,"conflict":false,"merged_commit":if state=="merged" {Some(CANDIDATE)} else {None},"installed_commit":null,"queue_policy_verified":true,"queue_state":state,"merged_commit_checks_verified":true});
        fs::write(dir.path().join("landing-state"), observation.to_string()).unwrap();
        assert!(pass(dir.path(), &script, &work(), None, false).is_err());
    }
}

#[test]
fn positively_observed_conflict_before_enqueue_requests_repair() {
    let dir = tempfile::tempdir().unwrap();
    let script = provider(dir.path());
    let observation = json!({"mode":"queue","exists":true,"head":HEAD,"base":BASE,"tested_head":null,"tested_base":null,"tested_merge":null,"ci":null,"conflict":true,"merged_commit":null,"installed_commit":null,"queue_policy_verified":true,"queue_state":"failed","merged_commit_checks_verified":false});
    fs::write(dir.path().join("landing-state"), observation.to_string()).unwrap();
    assert_eq!(
        pass(dir.path(), &script, &work(), None, false).unwrap()["action"],
        "retry"
    );
}

fn sha_state(ci: &str) -> Value {
    json!({"mode":"sha","exists":true,"head":HEAD,"base":BASE,"tested_head":HEAD,"tested_base":BASE,"tested_merge":HEAD,"ci":ci,"conflict":false,"merged_commit":null,"installed_commit":null,"main_ci":"success","main_head":BASE,"run_id":"20","failed_jobs":[],"already_failing":false,"review":"pass"})
}

#[test]
fn sha_infra_reruns_once_then_retries() {
    let dir = tempfile::tempdir().unwrap();
    let script = provider(dir.path());
    let path = dir.path().join("landing-state");
    // Unlike cancellation, a timeout is valid only for the tested CI, never main.
    fs::write(&path, sha_state("timed_out").to_string()).unwrap();
    let observed = observe(dir.path(), &script, &work()).unwrap();
    let run = |state, attempted| {
        pass_observed(dir.path(), &script, &work(), None, false, attempted, state).unwrap()
    };
    assert_eq!(run(observed.clone(), false)["action"], "rerun");
    assert_eq!(run(observed, true)["action"], "retry");
    assert_eq!(fs::read(dir.path().join("reruns")).unwrap(), b"1");
}

#[test]
fn sha_test_failure_retries_without_rerun_and_red_waits() {
    let dir = tempfile::tempdir().unwrap();
    let absent = dir.path().join("no-effects");
    let action = |state| {
        pass_observed(dir.path(), &absent, &work(), None, false, false, state).unwrap()["action"]
            .clone()
    };
    assert_eq!(action(sha_state("failure")), "retry");
    let mut red = sha_state("success");
    red["main_ci"] = json!("failure");
    assert_eq!(action(red), "wait");
    let mut review = sha_state("success");
    review["review"] = json!("blocker");
    assert_eq!(action(review), "retry");
    let mut already = sha_state("failure");
    already["already_failing"] = json!(true);
    assert_eq!(action(already), "wait");
    let mut conflict = sha_state("success");
    conflict["conflict"] = json!(true);
    assert_eq!(action(conflict), "retry");
    // 검토 없음(unknown or missing) is never a pass: it waits even with green CI.
    let mut unknown = sha_state("success");
    unknown["review"] = json!("unknown");
    assert_eq!(action(unknown), "wait");
    let mut missing = sha_state("success");
    missing["review"] = json!(null);
    assert_eq!(action(missing), "wait");
}

/// The handwritten reading in front of Lean `reviewerVerdict`: exit status, bytes and the
/// conditions of the same reviewer double the end-to-end flows run, in a real process.
#[test]
fn reviewer_process_output_reaches_the_proved_verdict() {
    let dir = tempfile::tempdir().unwrap();
    let reviewer = dir.path().join("reviewer");
    crate::process_support::fixture(&reviewer, "github-reviewer");
    let input = json!({"requirements":"r","evidence":[],"diff":""});
    let run = |mode: u8| {
        let scenario = json!({"scenario":{"mode":mode}});
        fs::write(dir.path().join("scenario.json"), scenario.to_string()).unwrap();
        github_provider::run_reviewer(&reviewer, &input)
    };
    for (mode, verdict, detail) in [
        (
            0,
            "pass",
            "fake reviewer pass / fake condition pass (fake reviewer observed",
        ),
        (
            8,
            "blocker",
            "fake reviewer blocker / fake condition blocker (diff",
        ),
        (9, "unknown", "검토 없음: 검토자 실행 실패"),
        (
            10,
            "unknown",
            "검토 없음: 검토자 출력이 구조화된 JSON이 아님",
        ),
        (
            13,
            "blocker",
            "fake reviewer pass / fake condition blocker (one",
        ),
        (
            14,
            "unknown",
            "검토 없음: 검토자 verdict가 pass/blocker/unknown 중 하나가 아님",
        ),
    ] {
        let (found, said) = run(mode);
        assert_eq!(
            (found.as_str(), said.contains(detail)),
            (verdict, true),
            "{mode}: {said}"
        );
    }
    // An internal blocker under an unanswered external review asks for repair with its own basis.
    let request = ("unknown".to_owned(), "Main review required".to_owned());
    let (review, review_detail) = external::combine(run(8), request);
    let observed = json!({"review":review,"review_detail":review_detail});
    let body = repair::retry_body(&work(), &observed, 0, 1);
    assert!(body.contains("fake reviewer blocker") && body.contains("관찰된 주장"));
    assert!(!body.contains("Main review required"), "{body}");
}

/// Lean `combineReview` proves the verdict; the detail names only a side that blocked.
#[test]
fn combined_review_detail_names_the_blocking_side() {
    let verdicts = ["pass", "blocker", "unknown"];
    for internal in verdicts {
        for outside in verdicts {
            let side = |v: &str, who: &str| (v.to_owned(), format!("{who} {v}"));
            let (verdict, detail) = external::combine(side(internal, "in"), side(outside, "out"));
            let blocked = verdict == "blocker";
            assert_eq!(
                (
                    detail.contains(&format!("in {internal}")),
                    detail.contains(&format!("out {outside}"))
                ),
                (
                    !blocked || internal == "blocker",
                    !blocked || outside == "blocker"
                ),
                "{internal} {outside}: {detail}"
            );
        }
    }
}

#[test]
fn review_receipt_is_carried_without_a_new_merge_gate() {
    let dir = tempfile::tempdir().unwrap();
    let script = provider(dir.path());
    assert_eq!(action(dir.path(), &script), "open");
    let opened = observe(dir.path(), &script, &work()).unwrap();
    let write = |review_commit: &str, review_receipt: &str| {
        let mut state = opened.clone();
        state["review_commit"] = json!(review_commit);
        state["review_receipt"] = json!(review_receipt);
        fs::write(dir.path().join("landing-state"), state.to_string()).unwrap();
    };
    write(HEAD, "review-head-1");
    let result = pass(dir.path(), &script, &work(), Some(CANDIDATE), false).unwrap();
    // The receipt follows the shipping record; the merge decision still follows CI and the exact head.
    assert_eq!(result["review_commit"], HEAD);
    assert_eq!(result["review_receipt"], "review-head-1");
    assert_eq!(result["action"], "merge");
    // A stale review head is carried, not gated: landing still follows its existing head rule.
    write(&"4".repeat(40), "review-stale");
    let result = pass(dir.path(), &script, &work(), Some(CANDIDATE), false).unwrap();
    assert_eq!(result["review_commit"], "4".repeat(40));
    assert_eq!(result["action"], "merge");
}

#[test]
fn timed_out_provider_kills_descendant_before_delayed_effect() {
    let dir = tempfile::tempdir().unwrap();
    let script = dir.path().join("provider");
    let effect = dir.path().join("effect");
    crate::process_support::fixture(&script, "unit-delay");
    assert!(
        bounded_for(
            Command::new(script),
            b"",
            std::time::Duration::from_millis(200)
        )
        .is_err()
    );
    std::thread::sleep(std::time::Duration::from_millis(1200));
    assert!(
        !effect.exists(),
        "nested child performed an effect after timeout"
    );
}

#[test]
fn provider_exit_and_pipe_eof_are_independent() {
    let run = |mode: &str| {
        let mut command = Command::new(crate::process_support::fixture_binary());
        command.arg(mode);
        bounded(command, &[])
    };
    // An inherited writer keeps the pipe open past the leader's exit.
    let start = std::time::Instant::now();
    assert!(run("inherited").unwrap().is_empty());
    assert!(start.elapsed() < std::time::Duration::from_secs(2));
    // EOF alone must not certify a still-running provider.
    assert!(
        run("close")
            .unwrap_err()
            .to_string()
            .contains("provider failed")
    );
    let output = |size: &str| {
        let mut command = Command::new("head");
        command.args(["-c", size, "/dev/zero"]);
        bounded(command, &[])
    };
    assert_eq!(output("65536").unwrap().len(), 65536);
    assert!(
        output("65537")
            .unwrap_err()
            .to_string()
            .contains("output exceeds limit")
    );
}
