use super::*;
use std::{fs, os::unix::fs::PermissionsExt};

const HEAD: &str = "1111111111111111111111111111111111111111";
const BASE: &str = "2222222222222222222222222222222222222222";
const CANDIDATE: &str = "3333333333333333333333333333333333333333";

fn provider(dir: &Path) -> std::path::PathBuf {
    let script = dir.join("provider");
    let state = dir.join("state");
    let body = format!(
        r##"#!/usr/bin/env python3
import json, pathlib, sys
p=pathlib.Path({state:?})
s=json.loads(p.read_text()) if p.exists() else {{"exists":False,"head":None,"base":None,"tested_head":None,"tested_base":None,"tested_merge":None,"ci":None,"conflict":False,"merged_commit":None,"installed_commit":None}}
r=json.load(sys.stdin)
op=r["operation"]
if op=="observe": print(json.dumps(s)); sys.exit(0)
if op=="open":
 s.update(exists=True,head={HEAD:?},base={BASE:?},tested_head={HEAD:?},tested_base={BASE:?},tested_merge={CANDIDATE:?},ci="success")
elif op=="merge":
 assert r["expected_head"]==s["head"] and r["expected_base"]==s["base"] and r["tested_merge"]==s["tested_merge"] and s["ci"]=="success"
 s["merged_commit"]=s["tested_merge"]
elif op=="install":
 assert r["merged_commit"]==s["merged_commit"]
 s["installed_commit"]=s["merged_commit"]
p.write_text(json.dumps(s))
print('{{"ok":true}}')
"##,
        state = state.to_string_lossy()
    );
    fs::write(&script, body).unwrap();
    fs::set_permissions(&script, fs::Permissions::from_mode(0o700)).unwrap();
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

fn recover_failed_merge(dir: &Path, provider: &Path, script: &str) -> String {
    fs::write(provider, script).unwrap();
    assert!(pass(dir, provider, &work(), Some(CANDIDATE), false).is_err());
    action(dir, provider)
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
        serde_json::from_slice(&fs::read(dir.path().join("state")).unwrap()).unwrap();
    assert_eq!(state["installed_commit"], CANDIDATE);
}

#[test]
fn stale_ci_waits_and_current_failure_requests_rework() {
    let dir = tempfile::tempdir().unwrap();
    let provider = provider(dir.path());
    pass(dir.path(), &provider, &work(), Some(CANDIDATE), false).unwrap();
    let path = dir.path().join("state");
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
    let script = fs::read_to_string(&provider).unwrap().replace(
        " s[\"merged_commit\"]=s[\"tested_merge\"]\n",
        " s[\"merged_commit\"]=s[\"tested_merge\"]\n p.write_text(json.dumps(s)); sys.exit(1)\n",
    );
    assert_eq!(
        recover_failed_merge(dir.path(), &provider, &script),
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
    let script = fs::read_to_string(&provider).unwrap().replace(
        "elif op==\"merge\":\n",
        "elif op==\"merge\":\n s[\"base\"]=\"4\"*40\n p.write_text(json.dumps(s))\n",
    );
    assert_eq!(recover_failed_merge(dir.path(), &provider, &script), "wait");
}

#[test]
fn unprotected_external_queue_activity_is_not_adopted() {
    let dir = tempfile::tempdir().unwrap();
    let script = dir.path().join("provider");
    for state in ["queued", "merged", "failed"] {
        let observation = json!({"mode":"queue","exists":true,"head":HEAD,"base":BASE,"tested_head":null,"tested_base":null,"tested_merge":null,"ci":null,"conflict":false,"merged_commit":if state=="merged" {Some(CANDIDATE)} else {None},"installed_commit":null,"queue_policy_verified":true,"queue_state":state,"merged_commit_checks_verified":true});
        fs::write(
            &script,
            format!("#!/bin/sh\nprintf '%s' '{}'\n", observation),
        )
        .unwrap();
        fs::set_permissions(&script, fs::Permissions::from_mode(0o700)).unwrap();
        assert!(pass(dir.path(), &script, &work(), None, false).is_err());
    }
}

#[test]
fn positively_observed_conflict_before_enqueue_requests_repair() {
    let dir = tempfile::tempdir().unwrap();
    let script = dir.path().join("provider");
    let observation = json!({"mode":"queue","exists":true,"head":HEAD,"base":BASE,"tested_head":null,"tested_base":null,"tested_merge":null,"ci":null,"conflict":true,"merged_commit":null,"installed_commit":null,"queue_policy_verified":true,"queue_state":"failed","merged_commit_checks_verified":false});
    fs::write(
        &script,
        format!("#!/bin/sh\nprintf '%s' '{}'\n", observation),
    )
    .unwrap();
    fs::set_permissions(&script, fs::Permissions::from_mode(0o700)).unwrap();
    assert_eq!(
        pass(dir.path(), &script, &work(), None, false).unwrap()["action"],
        "retry"
    );
}

fn sha_action(state: Value, rerun_attempted: bool) -> String {
    let dir = tempfile::tempdir().unwrap();
    let script = dir.path().join("provider");
    let payload = serde_json::to_string(&state).unwrap();
    fs::write(&script, format!("#!/usr/bin/env python3\nimport json,sys\nstate=json.loads({payload:?})\nrequest=json.load(sys.stdin)\nif request['operation']=='observe': print(json.dumps(state))\nelse: print(json.dumps({{'ok':True}}))\n")).unwrap();
    fs::set_permissions(&script, fs::Permissions::from_mode(0o700)).unwrap();
    let work = Work {
        task: "task".into(),
        report: "report".into(),
        commit: HEAD.into(),
    };
    let response = observe(dir.path(), &script, &work).unwrap();
    pass_observed(
        dir.path(),
        &script,
        &work,
        None,
        false,
        rerun_attempted,
        response,
    )
    .unwrap()["action"]
        .as_str()
        .unwrap()
        .to_owned()
}

fn sha_state(ci: Option<&str>) -> Value {
    json!({"mode":"sha","exists":true,"head":HEAD,"base":BASE,"tested_head":HEAD,"tested_base":BASE,"tested_merge":HEAD,"ci":ci,"conflict":false,"merged_commit":null,"installed_commit":null,"main_ci":"success","main_head":BASE,"run_id":"20","failed_jobs":[],"already_failing":false,"review":"pass"})
}

#[test]
fn sha_infra_reruns_once_then_retries() {
    let mut state = sha_state(Some("cancelled"));
    assert_eq!(sha_action(state.clone(), false), "rerun");
    assert_eq!(sha_action(state.clone(), true), "retry");
    state["ci"] = json!("startup_failure");
    assert_eq!(sha_action(state.clone(), false), "rerun");
    state["ci"] = json!("timed_out");
    assert_eq!(sha_action(state, false), "rerun");
}

#[test]
fn sha_test_failure_retries_without_rerun_and_red_waits() {
    let state = sha_state(Some("failure"));
    assert_eq!(sha_action(state.clone(), false), "retry");
    let mut red = sha_state(Some("success"));
    red["main_ci"] = json!("failure");
    assert_eq!(sha_action(red, false), "wait");
    let mut review = sha_state(Some("success"));
    review["review"] = json!("blocker");
    assert_eq!(sha_action(review, false), "retry");
    let mut already = sha_state(Some("failure"));
    already["already_failing"] = json!(true);
    assert_eq!(sha_action(already.clone(), false), "wait");
    already["already_failing"] = json!(false);
    assert_eq!(sha_action(already, false), "retry");
    let mut conflict = sha_state(Some("success"));
    conflict["conflict"] = json!(true);
    assert_eq!(sha_action(conflict, false), "retry");
    // 검토 없음(unknown or missing) is never a pass: it waits even with green CI.
    let mut unknown = sha_state(Some("success"));
    unknown["review"] = json!("unknown");
    assert_eq!(sha_action(unknown, false), "wait");
    let mut missing = sha_state(Some("success"));
    missing["review"] = json!(null);
    assert_eq!(sha_action(missing, false), "wait");
}

#[test]
fn review_receipt_is_carried_without_a_new_merge_gate() {
    let dir = tempfile::tempdir().unwrap();
    let script = dir.path().join("provider");
    let write = |review_commit: &str, review_receipt: &str| {
        fs::write(
            &script,
            format!(
                r##"#!/usr/bin/env python3
import json, sys
r=json.load(sys.stdin)
if r["operation"]=="observe":
    print(json.dumps({{"exists":True,"head":"{HEAD}","base":"{BASE}","tested_head":"{HEAD}","tested_base":"{BASE}","tested_merge":"{CANDIDATE}","ci":"success","conflict":False,"merged_commit":None,"installed_commit":None,"review_commit":"{review_commit}","review_receipt":"{review_receipt}"}}))
    sys.exit(0)
print('{{"ok":true}}')
"##,
            ),
        )
        .unwrap();
        fs::set_permissions(&script, fs::Permissions::from_mode(0o700)).unwrap();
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
    fs::write(
        &script,
        format!(
            "#!/bin/sh\n(sleep 1; printf x > '{}') &\nwait\n",
            effect.display()
        ),
    )
    .unwrap();
    fs::set_permissions(&script, fs::Permissions::from_mode(0o700)).unwrap();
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
        let mut command = Command::new(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../target/landing-fixture"
        ));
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
