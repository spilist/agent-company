use super::*;

fn stored(w: &Workspace, statement: &str, values: [&str; 2]) {
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    assert_eq!(db.execute(statement, values).unwrap(), 1);
}

fn make_legacy(w: &mut Workspace, qid: &str) {
    let mut effect = question(w, qid)["tailscale"].clone();
    w.stop();
    assert!(effect.as_object_mut().unwrap().remove("preview").is_some());
    let plan = json!({"effect": effect, "status": "retrying", "attempts": 1});
    stored(
        w,
        "UPDATE workspace_questions SET document=json_remove(document,'$.tailscale',?1) WHERE id=?2",
        ["$.tailscale_approval_digest", qid],
    );
    stored(
        w,
        "UPDATE workspace_tailscale_plans SET document=?1 WHERE question=?2",
        [&plan.to_string(), qid],
    );
    w.start();
}

#[test]
fn an_altered_substituted_or_legacy_plan_never_writes_the_policy() {
    let initial = json!({"acls": [], "hosts": {"existing": "100.64.0.8"}});
    let api = FakeApi::start(initial.clone());
    let mut w = started(&api);
    seed_vault(&w);
    let proposed = propose(&w, &api, "10000");
    let qid = id_of(&proposed);
    let grounds = question(&w, qid)["grounds"].as_str().unwrap().to_owned();
    stored(
        &w,
        "UPDATE workspace_questions SET document=json_set(document,'$.grounds',?1) WHERE id=?2",
        [&grounds.replace("svc:ac", "svc:other"), qid],
    );
    answer(&w, qid, "적용");
    assert!(wait_until(|| noticed(&w, "정책을 바꾸지 않았습니다")));
    assert_eq!(api.post_successes(), 0);
    assert_eq!(api.policy(), initial);

    let other_api = FakeApi::start(initial);
    other_api.add_concurrent_change();
    let other = started(&other_api);
    seed_vault(&other);
    let reviewed = propose(&other, &other_api, "10001");
    let substituted = question(&other, id_of(&reviewed))["tailscale"].clone();
    assert!(substituted.is_object());
    let proposed = propose(&w, &api, "10001");
    let qid = id_of(&proposed);
    api.add_concurrent_change();
    stored(
        &w,
        "UPDATE workspace_tailscale_plans SET document=json_set(document,'$.effect',json(?1)) WHERE question=?2",
        [&substituted.to_string(), qid],
    );
    answer(&w, qid, "적용");
    let unapplied = replacement(&w, qid);
    assert_eq!(api.post_successes(), 0);
    let mut policy = other_api.policy();
    assert_eq!(api.policy(), policy);

    make_legacy(&mut w, &unapplied);
    answer(&w, &unapplied, "적용");
    let applied = replacement(&w, &unapplied);
    assert!(question(&w, &applied)["tailscale"]["preview"].is_object());
    assert_eq!(api.post_successes(), 0);

    make_legacy(&mut w, &applied);
    policy["grants"] = json!([{"src":["tag:grokbot"],"dst":["svc:ac"],"ip":["tcp:10001"]}]);
    api.replace_policy(policy, 3);
    answer(&w, &applied, "적용");
    assert!(wait_until(|| noticed(&w, "적용된 것을 확인했습니다")));
    assert_eq!(api.post_successes(), 0);
}
