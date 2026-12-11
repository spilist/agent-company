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
    assert!(super::generated::rerun_allowed(0));
    assert!(!super::generated::rerun_allowed(1));
    assert!(super::generated::conflict_resume_allowed(2));
    assert!(!super::generated::conflict_resume_allowed(3));
    assert!(super::generated::review_allowed(1));
    assert!(!super::generated::review_allowed(2));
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
fn extension_note_keeps_the_reload_ask() {
    let changed = serde_json::json!({"result":"changed", "revision":"a", "reload_needed":true, "lines":["Synced extensions/muse from x at a to y.", "Reload extensions (`POST /api/ext/reload`) and verify `/api/capabilities` lists `muse`."]});
    let note = extension_line(Some(&changed));
    assert!(
        note.contains("Reload extensions"),
        "changed keeps reload: {note}"
    );
    let failed = serde_json::json!({"result":"failed", "revision":"a", "reload_needed":false, "lines":["SKIPPED extensions/muse sync: boom."]});
    assert_eq!(
        extension_line(Some(&failed)),
        "SKIPPED extensions/muse sync: boom."
    );
    let synced = serde_json::json!({"result":"synced", "revision":"a", "reload_needed":false, "lines":["Synced extensions/muse from x at a: already in sync."]});
    assert_eq!(extension_line(Some(&synced)), "");
    assert_eq!(extension_line(None), "");
}
