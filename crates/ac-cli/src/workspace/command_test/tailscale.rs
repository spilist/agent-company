#[path = "tailscale_recovery.rs"]
mod recovery;
#[path = "tailscale_api.rs"]
mod tailscale_api;
use self::tailscale_api::FakeApi;
use super::*;
use std::{
    io::Write,
    process::Stdio,
    thread,
    time::{Duration, Instant},
};

fn cli(w: &Workspace, api: &FakeApi, args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_ac"))
        .args(args)
        .env("HOME", w.directory.path())
        .env("AC_TAILSCALE_API", &api.url)
        .output()
        .unwrap()
}

fn seed_vault(w: &Workspace) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_ac"))
        .args(["vault", "import", "ac", "tailscale"])
        .env("HOME", w.directory.path())
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(b"TAILSCALE_OAUTH_CLIENT_ID=fixture-client\nTAILSCALE_OAUTH_CLIENT_SECRET=fixture-secret-123\n")
        .unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

fn started(api: &FakeApi) -> Workspace {
    let mut w = Workspace::new();
    std::fs::write(w.directory.path().join("tailscale-api"), &api.url).unwrap();
    w.stop();
    w.start();
    w.open();
    w
}

fn question(w: &Workspace, id: &str) -> Value {
    w.show()["questions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|question| question["id"] == id)
        .cloned()
        .unwrap()
}

fn wait_until(mut ready: impl FnMut() -> bool) -> bool {
    let deadline = Instant::now() + Duration::from_secs(12);
    while Instant::now() < deadline {
        if ready() {
            return true;
        }
        thread::sleep(Duration::from_millis(250));
    }
    false
}

fn answer(w: &Workspace, id: &str, body: &str) -> Value {
    let question = question(w, id);
    w.apply(
        &format!("answer-{id}"),
        "commander",
        json!({"operation":"answer","thread":question["thread"],"question":id,"basis":question["response_basis"],"body":body}),
    )
}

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

#[test]
fn tailscale_board_decision_applies_with_conflict_recovery_and_secret_boundary() {
    let initial = json!({
        "acls": [{"action":"accept","src":["tag:grokbot"],"dst":["100.64.0.1:10000"]}],
        "tagOwners": {"tag:grokbot": ["autogroup:admin"]},
        "groups": {"group:ops": ["member"]}
    });
    let api = FakeApi::start(initial.clone());
    let w = started(&api);
    let cred = w.credential("commander");
    let cred = cred.to_str().unwrap();
    let endpoint = w.endpoint.as_str();
    let thread = "ws-request-task";
    let bad = cli(
        &w,
        &api,
        &[
            "tailscale",
            "acl",
            "propose",
            endpoint,
            cred,
            thread,
            "tag:grokbot",
            "device",
            "10000",
        ],
    );
    assert!(
        !bad.status.success(),
        "a machine name cannot be a service destination"
    );
    assert_eq!(w.show()["questions"], json!([]));
    seed_vault(&w);
    let out = cli(
        &w,
        &api,
        &[
            "tailscale",
            "acl",
            "propose",
            endpoint,
            cred,
            thread,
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
    assert_eq!(proposed["state"], "proposed");
    let first = proposed["question"].as_str().unwrap().to_owned();
    let first_q = question(&w, &first);
    assert!(first_q["grounds"].as_str().unwrap().contains("svc:ac"));
    assert!(first_q["grounds"].as_str().unwrap().contains("tcp:10000"));
    assert_eq!(first_q["options"], json!(["적용", "나중에"]));
    assert_eq!(api.policy(), initial);
    let shown = w.show().to_string();
    assert!(!shown.contains("fixture-secret-123"));
    assert!(!shown.contains("fixture-token"));
    api.add_concurrent_change();
    answer(&w, &first, "적용");
    let opened = wait_until(|| {
        w.show()["questions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|question| {
                question["thread"] == thread
                    && question["current"] == true
                    && question["id"] != first
            })
    });
    assert!(opened, "a conflict opens a new current decision");
    let second = w.show()["questions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|question| question["thread"] == thread && question["current"] == true)
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_ne!(second, first);
    let after_conflict = api.policy();
    assert_eq!(after_conflict["hosts"]["other"], "100.64.0.9");
    assert!(
        after_conflict.get("grants").is_none(),
        "overwrite must be refused"
    );
    assert!(w.show()["comments"].as_array().unwrap().iter().any(|c| {
        c["actor"] == "controller" && c["body"].as_str().unwrap().contains("덮어쓰지 않았")
    }));
    let second_q = question(&w, &second);
    assert!(second_q["grounds"].as_str().unwrap().contains("svc:ac"));
    answer(&w, &second, "적용");
    assert!(wait_until(|| {
        api.policy()
            .get("grants")
            .and_then(Value::as_array)
            .is_some_and(|grants| !grants.is_empty())
    }));
    let applied = api.policy();
    assert_eq!(applied["acls"], initial["acls"]);
    assert_eq!(applied["tagOwners"], initial["tagOwners"]);
    assert_eq!(applied["groups"], initial["groups"]);
    assert_eq!(applied["hosts"]["other"], "100.64.0.9");
    assert_eq!(
        applied["grants"][0],
        json!({"src":["tag:grokbot"],"dst":["svc:ac"],"ip":["tcp:10000"]})
    );
    assert!(w.show()["comments"].as_array().unwrap().iter().any(
        |c| c["actor"] == "controller" && c["body"].as_str().unwrap().contains("적용했습니다")
    ));
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    let requests: String = db
        .query_row(
            "SELECT group_concat(coalesce(request,'') || coalesce(receipt,''),'') FROM workspace_requests",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert!(!requests.contains("fixture-secret-123"));
    assert!(!requests.contains("fixture-token"));
    let plans: String = db
        .query_row(
            "SELECT group_concat(document,'') FROM workspace_tailscale_plans",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert!(!plans.contains("fixture-secret-123"));
    assert!(!plans.contains("fixture-token"));
    let stderr =
        std::fs::read_to_string(w.directory.path().join("server.stderr")).unwrap_or_default();
    assert!(!stderr.contains("fixture-secret-123"));
    assert!(!stderr.contains("fixture-token"));
    let state = api.state.lock().unwrap();
    assert!(
        state
            .oauth_forms
            .iter()
            .any(|form| form.contains("fixture-secret-123"))
    );
    assert!(
        state
            .auth_headers
            .iter()
            .all(|header| header == "Bearer fixture-token")
    );
}

#[test]
fn recognized_commander_reply_applies_and_session_answer_is_rejected() {
    let api = FakeApi::start(json!({"acls": []}));
    let w = started(&api);
    let main_thread = w.apply(
        "own-main",
        "commander",
        json!({"operation":"discuss","target":{"kind":"main"},"body":"Own the product's first-use journey.","session":null}),
    )["result"]["thread"]
        .as_str()
        .unwrap()
        .to_owned();
    let source = w.show()["comments"][0]["source"].clone();
    w.apply(
        "commission",
        "commander",
        json!({"operation":"commission","role":"main","sessions":["worker-a"],"scope":{"kind":"company"},"capabilities":["create","work","manage","assess","publish"],"source":source,"reason":"fixture main"}),
    );
    w.apply(
        "bind-main",
        "worker-a",
        json!({"operation":"bind","commission":"commission","generation":0,"session":"worker-a","reason":"fixture bind","evidence":[{"reference":"fixture","observation":"Enrolled session bound."}]}),
    );
    seed_vault(&w);
    let cred = w.credential("commander");
    let cred = cred.to_str().unwrap();
    let out = cli(
        &w,
        &api,
        &[
            "tailscale",
            "acl",
            "propose",
            &w.endpoint,
            cred,
            &main_thread,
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
    let qid = proposed["question"].as_str().unwrap().to_owned();
    let asked = question(&w, &qid);
    let session_answer = w
        .command(
            "session-answer",
            "worker-a",
            json!({"operation":"answer","thread":main_thread,"question":qid,"basis":asked["response_basis"],"body":"적용"}),
        )
        .output()
        .unwrap();
    assert!(!session_answer.status.success());
    assert_eq!(api.policy().get("grants"), None);
    w.apply(
        "commander-reply",
        "commander",
        json!({"operation":"comment","thread":main_thread,"body":"적용해 주세요"}),
    );
    let digest = w.show()["comments"]
        .as_array()
        .unwrap()
        .iter()
        .find(|comment| comment["id"] == "commander-reply")
        .unwrap()["source"]["snapshot"]
        .clone();
    let basis = w.show()["threads"]
        .as_array()
        .unwrap()
        .iter()
        .find(|thread| thread["id"] == main_thread)
        .unwrap()["basis"]
        .clone();
    w.apply(
        "recognize",
        "worker-a",
        json!({"operation":"recognize_answer","thread":main_thread,"question":qid,"basis":basis,"comment":"commander-reply","digest":digest,"choice":"적용","rationale":"사령관이 적용을 명확히 말했다"}),
    );
    assert!(wait_until(|| {
        api.policy()
            .get("grants")
            .and_then(Value::as_array)
            .is_some_and(|grants| !grants.is_empty())
    }));
    let bad = w.apply(
        "attempt-basis",
        "commander",
        json!({"operation":"discuss","target":{"kind":"main"},"body":"second","session":null}),
    )["result"]["thread"]
        .as_str()
        .unwrap()
        .to_owned();
    let bad_basis = w.show()["threads"]
        .as_array()
        .unwrap()
        .iter()
        .find(|thread| thread["id"] == bad)
        .unwrap()["basis"]
        .clone();
    let denied = w
        .command(
            "session-respondent",
            "commander",
            json!({"operation":"question","thread":bad,"basis":bad_basis,"body":"Apply?","options":["적용","나중에"],"respondent":"worker-a","affects":[],"supersedes":null,"tailscale":{"kind":"acl","source":"tag:grokbot","service":"svc:ac","port":10000,"base_etag":"\"v1\""}}),
        )
        .output()
        .unwrap();
    assert!(
        !denied.status.success(),
        "only a commander question may carry an effect"
    );
}

#[test]
fn missing_oauth_decision_shows_exact_steps_and_continues_after_done() {
    let api = FakeApi::start(json!({"acls": []}));
    let w = started(&api);
    let cred = w.credential("commander");
    let cred = cred.to_str().unwrap();
    let thread = "ws-request-task";
    let out = cli(
        &w,
        &api,
        &[
            "tailscale",
            "acl",
            "propose",
            &w.endpoint,
            cred,
            thread,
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
    let opened: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(opened["state"], "needs_oauth");
    let setup = opened["question"].as_str().unwrap().to_owned();
    let card = question(&w, &setup);
    let grounds = card["grounds"].as_str().unwrap();
    for needed in [
        "console.tailscale.com/admin/settings/trust-credentials",
        "policy_file",
        "devices:posture_attributes",
        "devices:core:read",
        "read -rsp",
        "ac vault import ac tailscale",
    ] {
        assert!(grounds.contains(needed), "missing {needed} in {grounds}");
    }
    assert_eq!(card["options"], json!(["했다", "나중에"]));
    assert_eq!(api.oauth_count(), 0);
    assert_eq!(api.auth_count(), 0);
    seed_vault(&w);
    answer(&w, &setup, "했다");
    let continued = wait_until(|| {
        w.show()["questions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|question| question["thread"] == thread && question["current"] == true)
    });
    assert!(continued, "했다 with vault present opens the ACL decision");
    let acl_question = w.show()["questions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|question| question["thread"] == thread && question["current"] == true)
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_ne!(acl_question, setup);
    let acl_card = question(&w, &acl_question);
    assert!(acl_card["grounds"].as_str().unwrap().contains("svc:ac"));
    assert_eq!(api.policy().get("grants"), None);
    answer(&w, &acl_question, "적용");
    assert!(wait_until(|| {
        api.policy()
            .get("grants")
            .and_then(Value::as_array)
            .is_some_and(|grants| !grants.is_empty())
    }));
}

#[test]
fn missing_vault_after_done_repeats_the_recipe_without_looping() {
    let api = FakeApi::start(json!({}));
    let w = started(&api);
    let cred = w.credential("commander");
    let cred = cred.to_str().unwrap();
    let thread = "ws-request-task";
    let out = cli(
        &w,
        &api,
        &[
            "tailscale",
            "acl",
            "propose",
            &w.endpoint,
            cred,
            thread,
            "tag:grokbot",
            "svc:ac",
            "10000",
        ],
    );
    assert!(out.status.success());
    let opened: Value = serde_json::from_slice(&out.stdout).unwrap();
    let setup = opened["question"].as_str().unwrap().to_owned();
    answer(&w, &setup, "했다");
    let commented = wait_until(|| {
        w.show()["comments"].as_array().unwrap().iter().any(|c| {
            c["actor"] == "controller" && c["body"].as_str().unwrap().contains("아직 없습니다")
        })
    });
    assert!(commented);
    let shown = w.show();
    let comment = shown["comments"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["actor"] == "controller")
        .unwrap();
    let body = comment["body"].as_str().unwrap();
    assert!(body.contains("read -rsp"));
    assert!(body.contains("ac vault import ac tailscale"));
    assert!(
        shown["questions"]
            .as_array()
            .unwrap()
            .iter()
            .all(|question| question["current"] == false)
    );
    assert_eq!(api.auth_count(), 0);
}
