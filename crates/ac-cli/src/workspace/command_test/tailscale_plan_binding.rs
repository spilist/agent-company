use super::*;

#[test]
fn altered_visible_preview_never_writes_the_policy() {
    let initial = json!({"acls": [], "hosts": {"existing": "100.64.0.8"}});
    let api = FakeApi::start(initial.clone());
    let w = started(&api);
    seed_vault(&w);
    let cred = w.credential("commander");
    let out = cli(
        &w,
        &api,
        &[
            "tailscale",
            "acl",
            "propose",
            &w.endpoint,
            cred.to_str().unwrap(),
            "ws-request-task",
            "tag:grokbot",
            "svc:ac",
            "10000",
        ],
    );
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let proposed: Value = serde_json::from_slice(&out.stdout).unwrap();
    let qid = proposed["question"].as_str().unwrap();
    let shown = question(&w, qid)["grounds"]
        .as_str()
        .unwrap()
        .replace("svc:ac", "svc:other");
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    db.execute(
        "UPDATE workspace_questions SET document=json_set(document,'$.grounds',?1) WHERE id=?2",
        rusqlite::params![shown, qid],
    )
    .unwrap();

    answer(&w, qid, "적용");
    assert!(wait_until(|| {
        w.show()["comments"]
            .as_array()
            .unwrap()
            .iter()
            .any(|comment| {
                comment["actor"] == "controller"
                    && comment["body"]
                        .as_str()
                        .is_some_and(|body| body.contains("정책을 바꾸지 않았습니다"))
            })
    }));
    assert_eq!(api.post_successes(), 0);
    assert_eq!(api.policy(), initial);
}

#[test]
fn replacing_the_plan_row_cannot_substitute_another_reviewed_plan() {
    let initial = json!({"acls": [], "hosts": {"existing": "100.64.0.8"}});
    let api = FakeApi::start(initial.clone());
    let w = started(&api);
    seed_vault(&w);
    let cred = w.credential("commander");
    let out = cli(
        &w,
        &api,
        &[
            "tailscale",
            "acl",
            "propose",
            &w.endpoint,
            cred.to_str().unwrap(),
            "ws-request-task",
            "tag:grokbot",
            "svc:ac",
            "10000",
        ],
    );
    assert!(out.status.success());
    let qid = serde_json::from_slice::<Value>(&out.stdout).unwrap()["question"]
        .as_str()
        .unwrap()
        .to_owned();

    let other_api = FakeApi::start(initial.clone());
    other_api.add_concurrent_change();
    let other = started(&other_api);
    seed_vault(&other);
    let other_cred = other.credential("commander");
    let out = cli(
        &other,
        &other_api,
        &[
            "tailscale",
            "acl",
            "propose",
            &other.endpoint,
            other_cred.to_str().unwrap(),
            "ws-request-task",
            "tag:grokbot",
            "svc:ac",
            "10000",
        ],
    );
    assert!(out.status.success());
    let other_qid = serde_json::from_slice::<Value>(&out.stdout).unwrap()["question"]
        .as_str()
        .unwrap()
        .to_owned();
    let substituted = question(&other, &other_qid)["tailscale"].clone();
    assert!(substituted.is_object());

    api.add_concurrent_change();
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    let document: String = db
        .query_row(
            "SELECT document FROM workspace_tailscale_plans WHERE question=?1",
            [&qid],
            |row| row.get(0),
        )
        .unwrap();
    let mut plan: Value = serde_json::from_str(&document).unwrap();
    plan["effect"] = substituted;
    db.execute(
        "UPDATE workspace_tailscale_plans SET document=?1 WHERE question=?2",
        rusqlite::params![plan.to_string(), qid],
    )
    .unwrap();

    answer(&w, &qid, "적용");
    assert!(wait_until(|| {
        w.show()["questions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|question| {
                question["thread"] == "ws-request-task"
                    && question["current"] == true
                    && question["id"] != qid.as_str()
            })
    }));
    assert_eq!(api.post_successes(), 0);
    assert_eq!(api.policy(), other_api.policy());
}

fn make_retrying_plan_legacy(w: &mut Workspace, qid: &str) {
    w.stop();
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    let document: String = db
        .query_row(
            "SELECT document FROM workspace_questions WHERE id=?1",
            [qid],
            |row| row.get(0),
        )
        .unwrap();
    let question: Value = serde_json::from_str(&document).unwrap();
    let mut effect = question["tailscale"].clone();
    effect.as_object_mut().unwrap().remove("preview");
    let plan = json!({"effect": effect, "status": "retrying", "attempts": 1});
    db.execute(
        "UPDATE workspace_questions SET document=json_remove(document,'$.tailscale','$.tailscale_approval_digest') WHERE id=?1",
        [qid],
    )
    .unwrap();
    db.execute(
        "UPDATE workspace_tailscale_plans SET document=?1 WHERE question=?2",
        rusqlite::params![plan.to_string(), qid],
    )
    .unwrap();
}

#[test]
fn legacy_retrying_acl_is_reconciled_without_writing() {
    for already_applied in [false, true] {
        let initial = json!({"acls": [], "hosts": {"existing": "100.64.0.8"}});
        let api = FakeApi::start(initial.clone());
        let mut w = started(&api);
        seed_vault(&w);
        let cred = w.credential("commander");
        let out = cli(
            &w,
            &api,
            &[
                "tailscale",
                "acl",
                "propose",
                &w.endpoint,
                cred.to_str().unwrap(),
                "ws-request-task",
                "tag:grokbot",
                "svc:ac",
                "10000",
            ],
        );
        assert!(out.status.success());
        let qid = serde_json::from_slice::<Value>(&out.stdout).unwrap()["question"]
            .as_str()
            .unwrap()
            .to_owned();
        make_retrying_plan_legacy(&mut w, &qid);
        if already_applied {
            let mut applied = initial;
            applied["grants"] =
                json!([{"src":["tag:grokbot"],"dst":["svc:ac"],"ip":["tcp:10000"]}]);
            api.replace_policy(applied.clone(), 2);
        }
        w.start();
        w.open();
        answer(&w, &qid, "적용");
        if already_applied {
            assert!(wait_until(|| {
                w.show()["comments"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|comment| {
                        comment["actor"] == "controller"
                            && comment["body"]
                                .as_str()
                                .is_some_and(|body| body.contains("적용된 것을 확인했습니다"))
                    })
            }));
        } else {
            assert!(wait_until(|| {
                w.show()["questions"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|question| {
                        question["thread"] == "ws-request-task"
                            && question["current"] == true
                            && question["id"] != qid.as_str()
                            && question["tailscale"]["preview"].is_object()
                    })
            }));
        }
        assert_eq!(api.post_successes(), 0);
    }
}
