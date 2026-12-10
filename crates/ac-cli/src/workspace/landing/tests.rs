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

#[test]
fn opens_tests_exact_integration_then_merges_and_installs() {
    let dir = tempfile::tempdir().unwrap();
    let provider = provider(dir.path());
    for expected in ["open", "merge", "install", "done"] {
        assert_eq!(
            pass(dir.path(), &provider, &work()).unwrap()["action"],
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
    pass(dir.path(), &provider, &work()).unwrap();
    let path = dir.path().join("state");
    let mut state: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    state["tested_base"] = json!(HEAD);
    fs::write(&path, serde_json::to_vec(&state).unwrap()).unwrap();
    assert_eq!(
        pass(dir.path(), &provider, &work()).unwrap()["action"],
        "wait"
    );
    state["tested_base"] = json!(BASE);
    state["ci"] = json!("failure");
    fs::write(&path, serde_json::to_vec(&state).unwrap()).unwrap();
    assert_eq!(
        pass(dir.path(), &provider, &work()).unwrap()["action"],
        "retry"
    );
    state["ci"] = json!("pending");
    state["conflict"] = json!(true);
    fs::write(&path, serde_json::to_vec(&state).unwrap()).unwrap();
    assert_eq!(
        pass(dir.path(), &provider, &work()).unwrap()["action"],
        "retry"
    );
}
