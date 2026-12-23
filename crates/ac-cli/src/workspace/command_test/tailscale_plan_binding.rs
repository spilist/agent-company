use super::*;

fn proposed() -> (Value, FakeApi, Workspace, String) {
    let initial = json!({"acls": [], "hosts": {"existing": "100.64.0.8"}});
    let api = FakeApi::start(initial.clone());
    let w = started(&api);
    seed_vault(&w);
    let question = id_of(&propose(&w, &api, "10000")).to_owned();
    (initial, api, w, question)
}

fn stored(w: &Workspace, statement: &str, values: [&str; 2]) {
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    assert_eq!(db.execute(statement, values).unwrap(), 1);
}

#[test]
fn altered_visible_preview_never_writes_the_policy() {
    let (initial, api, w, qid) = proposed();
    let grounds = question(&w, &qid)["grounds"].as_str().unwrap().to_owned();
    stored(
        &w,
        "UPDATE workspace_questions SET document=json_set(document,'$.grounds',?1) WHERE id=?2",
        [&grounds.replace("svc:ac", "svc:other"), &qid],
    );
    answer(&w, &qid, "적용");
    assert!(wait_until(|| noticed(&w, "정책을 바꾸지 않았습니다")));
    assert_eq!(api.post_successes(), 0);
    assert_eq!(api.policy(), initial);
}

#[test]
fn replacing_the_plan_row_cannot_substitute_another_reviewed_plan() {
    let (initial, api, w, qid) = proposed();
    let other_api = FakeApi::start(initial);
    other_api.add_concurrent_change();
    let other = started(&other_api);
    seed_vault(&other);
    let reviewed = propose(&other, &other_api, "10000");
    let substituted = question(&other, id_of(&reviewed))["tailscale"].clone();
    assert!(substituted.is_object());

    api.add_concurrent_change();
    stored(
        &w,
        "UPDATE workspace_tailscale_plans SET document=json_set(document,'$.effect',json(?1)) WHERE question=?2",
        [&substituted.to_string(), &qid],
    );
    answer(&w, &qid, "적용");
    replacement(&w, &qid);
    assert_eq!(api.post_successes(), 0);
    assert_eq!(api.policy(), other_api.policy());
}

#[test]
fn legacy_retrying_acl_is_reconciled_without_writing() {
    for already_applied in [false, true] {
        let (mut policy, api, mut w, qid) = proposed();
        let mut effect = question(&w, &qid)["tailscale"].clone();
        w.stop();
        effect.as_object_mut().unwrap().remove("preview");
        let plan = json!({"effect": effect, "status": "retrying", "attempts": 1});
        stored(
            &w,
            "UPDATE workspace_questions SET document=json_remove(document,'$.tailscale',?1) WHERE id=?2",
            ["$.tailscale_approval_digest", &qid],
        );
        stored(
            &w,
            "UPDATE workspace_tailscale_plans SET document=?1 WHERE question=?2",
            [&plan.to_string(), &qid],
        );
        if already_applied {
            policy["grants"] = json!([{"src":["tag:grokbot"],"dst":["svc:ac"],"ip":["tcp:10000"]}]);
            api.replace_policy(policy, 2);
        }
        w.start();
        w.open();
        answer(&w, &qid, "적용");
        if already_applied {
            assert!(wait_until(|| noticed(&w, "적용된 것을 확인했습니다")));
        } else {
            let next = question(&w, &replacement(&w, &qid));
            assert!(next["tailscale"]["preview"].is_object());
        }
        assert_eq!(api.post_successes(), 0);
    }
}
