use super::*;
use std::{fs, os::unix::fs::PermissionsExt};

#[test]
fn fake_gh_receives_head_fenced_enqueue_and_never_direct_merge() {
    let dir = tempfile::tempdir().unwrap();
    let binary = dir.path().join("gh");
    let capture = dir.path().join("request");
    fs::write(&binary, format!("#!/bin/sh\ncat > '{}'\nprintf '%s' '{{\"data\":{{\"enqueuePullRequest\":{{\"mergeQueueEntry\":{{\"id\":\"Q\"}}}}}}}}'\n", capture.display())).unwrap();
    fs::set_permissions(&binary, fs::Permissions::from_mode(0o700)).unwrap();
    let gh = GitHub {
        repository: "owner/repository",
        executable: &binary,
    };
    let head = "1".repeat(40);
    assert!(gh.enqueue("PR_id", &head).is_ok());
    let request: Value = serde_json::from_slice(&fs::read(capture).unwrap()).unwrap();
    assert_eq!(request["variables"]["head"], head);
    assert!(
        request["query"]
            .as_str()
            .unwrap()
            .contains("enqueuePullRequest")
    );
    assert!(
        !request["query"]
            .as_str()
            .unwrap()
            .contains("mergePullRequest")
    );
    assert!(gh.enqueue("PR_id", "short").is_err());
}

#[test]
fn queue_policy_and_exact_required_checks_fail_closed() {
    let rules = json!([
        {"type":"merge_queue","ruleset_id":1,"ruleset_source_type":"Repository","ruleset_source":"owner/repo","parameters":{"grouping_strategy":"ALLGREEN","merge_method":"MERGE","max_entries_to_merge":1,"min_entries_to_merge":1}},
        {"type":"required_status_checks","ruleset_id":1,"ruleset_source_type":"Repository","ruleset_source":"owner/repo","parameters":{"required_status_checks":[{"context":"verify","integration_id":12}]}}
    ]);
    let details = vec![
        json!({"id":1,"source_type":"Repository","source":"owner/repo","enforcement":"active","bypass_actors":[]}),
    ];
    let required = qualified_policy(&rules, &details).unwrap();
    let checks = json!({"check_runs":[{"name":"verify","app":{"id":12},"status":"completed","conclusion":"success"}]});
    assert!(required_checks_pass(
        &required,
        &checks,
        &json!({"statuses":[]})
    ));
    let mut changed = checks.clone();
    changed["check_runs"][0]["app"]["id"] = json!(13);
    assert!(!required_checks_pass(
        &required,
        &changed,
        &json!({"statuses":[]})
    ));
    changed = checks.clone();
    changed["check_runs"][0]["conclusion"] = json!("failure");
    assert!(!required_checks_pass(
        &required,
        &changed,
        &json!({"statuses":[]})
    ));
    assert!(qualified_policy(&rules, &[json!({"id":1,"source_type":"Repository","source":"owner/repo","enforcement":"active","bypass_actors":[{"actor_id":4}]})]).is_none());
    let mut changed = rules.clone();
    changed[0]["parameters"]["max_entries_to_merge"] = json!(2);
    assert!(qualified_policy(&changed, &details).is_none());
}

#[test]
fn removal_must_follow_durable_baseline_and_active_entry_wins() {
    let mut remote = json!({"merged":false,"mergeable":"CONFLICTING","mergeQueueEntry":null,"timelineItems":{"nodes":[{"id":"old","reason":"failed"}]}});
    assert_eq!(
        queue_state(&remote, Some(Some("old")), false, None).unwrap(),
        None
    );
    remote["timelineItems"]["nodes"]
        .as_array_mut()
        .unwrap()
        .push(json!({"id":"new","reason":"failed"}));
    assert_eq!(
        queue_state(&remote, Some(Some("old")), false, None).unwrap(),
        None
    );
    assert_eq!(
        queue_state(&remote, Some(Some("old")), true, None).unwrap(),
        Some("failed".into())
    );
    remote["mergeQueueEntry"] = json!({"id":"entry"});
    assert_eq!(
        queue_state(&remote, Some(Some("old")), true, None).unwrap(),
        Some("queued".into())
    );
    remote["mergeQueueEntry"] = Value::Null;
    assert_eq!(
        queue_state(&remote, Some(Some("evicted-baseline")), true, None).unwrap(),
        None
    );
}

#[test]
fn fake_gh_observes_merged_candidate_and_required_checks() {
    let dir = tempfile::tempdir().unwrap();
    let binary = dir.path().join("gh");
    let script = r#"#!/usr/bin/env python3
import json,sys
path=sys.argv[sys.argv.index('--method')+2]
if path.startswith('repos/o/r/rules/branches/'):
    result=[{'type':'merge_queue','ruleset_id':1,'ruleset_source_type':'Repository','ruleset_source':'o/r','parameters':{'grouping_strategy':'ALLGREEN','merge_method':'MERGE','max_entries_to_merge':1,'min_entries_to_merge':1}},{'type':'required_status_checks','ruleset_id':1,'ruleset_source_type':'Repository','ruleset_source':'o/r','parameters':{'required_status_checks':[{'context':'verify','integration_id':9}]}}]
elif path=='repos/o/r/rulesets/1': result={'id':1,'source_type':'Repository','source':'o/r','enforcement':'active','bypass_actors':[]}
elif path=='graphql': result={'data':{'repository':{'pullRequest':{'id':'PR_1','headRefOid':'1'*40,'mergeable':'MERGEABLE','merged':True,'mergeCommit':{'oid':'3'*40},'mergeQueueEntry':None,'timelineItems':{'nodes':[]}}}}}
elif '/check-runs?' in path: result={'total_count':1,'check_runs':[{'name':'verify','app':{'id':9},'status':'completed','conclusion':'success'}]}
elif '/status?' in path: result={'total_count':0,'statuses':[]}
else: raise RuntimeError(path)
print(json.dumps(result))
"#;
    fs::write(&binary, script).unwrap();
    fs::set_permissions(&binary, fs::Permissions::from_mode(0o700)).unwrap();
    let gh = GitHub {
        repository: "o/r",
        executable: &binary,
    };
    let pull = json!({"number":1,"head":{"sha":"1".repeat(40)},"base":{"sha":"2".repeat(40)}});
    let result = gh
        .observe(&pull, &"1".repeat(40), None, None, false)
        .unwrap();
    assert_eq!(result["queue_state"], "merged");
    assert_eq!(result["merged_commit"], "3".repeat(40));
    assert_eq!(result["merged_commit_checks_verified"], true);
    assert_eq!(result["queue_policy_verified"], true);
}
