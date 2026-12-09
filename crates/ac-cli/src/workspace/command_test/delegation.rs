use super::{Workspace, success};
use serde_json::{Value, json};
use std::{fs, process::Command};

fn discuss(w: &Workspace, key: &str, actor: &str, document: &str) -> String {
    w.apply(key,actor,json!({"operation":"discuss","target":{"kind":"document","id":document,"reference":"docs/Development.md","version":"fixture-v1","anchor":"Preserve original intent"},"body":"Authorize the fixture workers to execute, assess and publish within this fixture.","session":null}))["result"]["thread"].as_str().unwrap().into()
}
fn grant(w: &Workspace, key: &str, capabilities: Value, scope: Value) {
    w.apply(key,"commander",json!({"operation":"grant","session":"worker-a","scope":scope,"capabilities":capabilities,"source":w.show()["comments"][0]["source"],"reason":"The preserved original authorizes this fixture scope."}));
}
fn basis(w: &Workspace, thread: &str) -> Value {
    w.show()["threads"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == thread)
        .unwrap()["basis"]
        .clone()
}
fn proposal(w: &Workspace, thread: &str, required: u8) -> Value {
    json!({"operation":"propose","thread":thread,"basis":basis(w,thread),"title":"Observed conclusion","markdown":"The original input was considered. A later input must invalidate currency.","critique":{"required":required,"reason":"This fixture selects the review requirement explicitly.","exception":null}})
}
fn publish(w: &Workspace, thread: &str, proposal: &str) -> Value {
    json!({"operation":"publish","thread":thread,"proposal":proposal,"digest":w.show()["wiki"]["proposals"].as_array().unwrap().iter().find(|p|p["id"]==proposal).unwrap()["digest"]})
}
fn review(w: &Workspace, thread: &str, proposal: &str, context: &str, lens: &str) -> Value {
    let p = w.stored_proposal(proposal);
    json!({"operation":"review","thread":thread,"proposal":proposal,"review":{"digest":p["digest"],"basis":p["basis"],"context":context,"lens":lens,"evidence":[{"reference":"fixture independent review","observation":"Read the exact proposal and basis."}],"verdict":"pass","complete":true,"available":true,"unread":"External integrations are excluded.","findings":[]}})
}

#[test]
fn a_source_backed_grant_enables_a_task_and_non_task_knowledge_without_further_commander_writes() {
    let w = Workspace::new();
    let document = discuss(&w, "original", "commander", "authority-source");
    grant(
        &w,
        "delegation",
        json!(["create", "work", "assess", "publish"]),
        json!({"kind":"company"}),
    );
    let receipts_before = w.show()["journal"]["entries"].as_array().unwrap().len();
    assert_eq!(receipts_before, 0);
    let receipt = w.apply("delegated-task","worker-a",json!({"operation":"open","title":"Qualified improvement","body":"I will implement the preserved instruction.","requirements":"Preserve authority and exact input.","session":null,"consumer":"worker-a"}));
    let task = receipt["result"]["object"].as_str().unwrap();
    let expected = basis(&w, task)["task"]["expected"].clone();
    let pickup = w.apply(
        "delegated-pickup",
        "worker-a",
        json!({"operation":"take","task":task,"expected":expected}),
    );
    assert_eq!(pickup["boundary"], "authenticated_workspace");
    assert_eq!(pickup["authority"]["id"], "delegation");
    let expected = basis(&w, task)["task"]["expected"].clone();
    w.apply("delegated-report","worker-a",json!({"operation":"report","task":task,"expected":expected,"sortie":pickup["result"]["key"],"summary":"The fixture is implemented.","evidence":[{"reference":"fixture","observation":"Inspected original input and authority."}]}));
    w.apply("technical-acceptance","worker-a",json!({"operation":"assess","task":task,"expected":expected,"report":"ws-delegated-report","verdict":"accept","summary":"The named technical consumer observed the result.","evidence":[{"reference":"fixture","observation":"Original bytes and actor are preserved."}]}));
    w.apply("task-proposal", "worker-a", proposal(&w, task, 2));
    w.apply(
        "intent-review",
        "worker-a",
        review(&w, task, "task-proposal", "fresh-intent", "intent"),
    );
    w.reject(
        "missing-review",
        "worker-a",
        publish(&w, task, "task-proposal"),
    );
    w.apply(
        "state-review",
        "worker-a",
        review(&w, task, "task-proposal", "fresh-state", "state ownership"),
    );
    w.apply(
        "task-adoption",
        "worker-a",
        publish(&w, task, "task-proposal"),
    );
    // This conversation has no task/report basis and creates no additional task.
    w.apply("document-proposal", "worker-a", proposal(&w, &document, 0));
    w.apply(
        "document-adoption",
        "worker-a",
        publish(&w, &document, "document-proposal"),
    );
    let view = w.show();
    assert_eq!(view["journal"]["tasks"].as_array().unwrap().len(), 1);
    assert_eq!(
        view["journal"]["tasks"][0]["assessments"][0]["consumer"],
        "worker-a"
    );
    assert!(
        view["journal"]["entries"]
            .as_array()
            .unwrap()
            .iter()
            .all(|e| e["request"]["actor"] == "worker-a")
    );
    assert!(
        view["wiki"]["publications"]
            .as_array()
            .unwrap()
            .iter()
            .all(|p| p["current"] == true)
    );
    assert_eq!(
        view["journal"]["missions"][0]["revisions"][0]["source"]["event"],
        "original"
    );
    assert_eq!(view["comments"][1]["actor"], "worker-a");
}

#[test]
fn complete_prefix_and_context_changes_reject_stale_proposals_and_review_reuse() {
    let w = Workspace::new();
    let thread = discuss(&w, "original", "commander", "input-coverage");
    grant(
        &w,
        "delegation",
        json!(["publish", "manage"]),
        json!({"kind":"target","key":"document:input-coverage"}),
    );
    let old = proposal(&w, &thread, 2);
    w.apply("proposal-a", "worker-a", old.clone());
    let old_review = review(&w, &thread, "proposal-a", "review-a", "state");
    w.apply("review-a", "worker-a", old_review.clone());
    w.apply("new-input","worker-b",json!({"operation":"comment","thread":thread,"body":"This unresolved input must remain visible."}));
    w.reject("late-proposal", "worker-a", old);
    w.reject(
        "late-adoption",
        "worker-a",
        publish(&w, &thread, "proposal-a"),
    );
    w.apply("proposal-b", "worker-a", proposal(&w, &thread, 2));
    let mut reused = old_review.clone();
    reused["proposal"] = json!("proposal-b");
    // Even after explicitly supplying B's digest, A's prefix is not B's basis.
    reused["review"]["digest"] = publish(&w, &thread, "proposal-b")["digest"].clone();
    w.reject("reused-prefix-review", "worker-a", reused);
    let context = json!({"kind":"document","id":"input-coverage","reference":"docs/Development.md","version":"fixture-v2","anchor":"A different observed passage"});
    w.apply("changed-context","worker-a",json!({"operation":"context","thread":thread,"revision":1,"target":context,"reason":"The document changed."}));
    w.apply("proposal-c", "worker-a", proposal(&w, &thread, 2));
    let mut reused = review(&w, &thread, "proposal-b", "review-b", "intent");
    reused["proposal"] = json!("proposal-c");
    reused["review"]["digest"] = publish(&w, &thread, "proposal-c")["digest"].clone();
    w.reject("reused-context-review", "worker-a", reused);
    let mut one = proposal(&w, &thread, 1);
    w.reject("unexplained-exception", "worker-a", one.clone());
    one["critique"]["exception"] = json!(
        "The second source is unavailable and cannot add independent evidence to this bounded fixture."
    );
    w.apply("one-review-proposal", "worker-a", one);
    let mut incomplete = review(&w, &thread, "one-review-proposal", "interrupted", "intent");
    incomplete["review"]["complete"] = json!(false);
    w.apply("incomplete-review", "worker-a", incomplete);
    w.reject(
        "incomplete-adoption",
        "worker-a",
        publish(&w, &thread, "one-review-proposal"),
    );
    w.apply(
        "complete-review",
        "worker-a",
        review(&w, &thread, "one-review-proposal", "complete", "intent"),
    );
    w.reject(
        "duplicate-context",
        "worker-a",
        review(
            &w,
            &thread,
            "one-review-proposal",
            "complete",
            "another lens",
        ),
    );
    w.apply(
        "adoption",
        "worker-a",
        publish(&w, &thread, "one-review-proposal"),
    );
    w.apply("later-input","worker-b",json!({"operation":"comment","thread":thread,"body":"Later input invalidates the displayed conclusion."}));
    assert_eq!(w.show()["wiki"]["publications"][0]["current"], false);
}

#[test]
fn pending_adoption_rechecks_original_grant_and_prefix_while_preserving_written_bytes() {
    for interrupt in ["revoke", "comment", "review"] {
        let w = Workspace::new();
        let thread = discuss(&w, "original", "commander", "recovery");
        grant(
            &w,
            "original-grant",
            json!(["publish"]),
            json!({"kind":"company"}),
        );
        w.apply(
            "proposal",
            "worker-a",
            proposal(&w, &thread, if interrupt == "review" { 2 } else { 0 }),
        );
        if interrupt == "review" {
            for (context, lens) in [("first", "intent"), ("second", "state")] {
                w.apply(
                    context,
                    "worker-a",
                    review(&w, &thread, "proposal", context, lens),
                );
            }
        }
        let command = publish(&w, &thread, "proposal");
        let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
        db.execute_batch("CREATE TRIGGER stop_adoption BEFORE INSERT ON workspace_wiki_heads BEGIN SELECT RAISE(ABORT,'fixture after file creation'); END;").unwrap();
        w.reject("publication", "worker-a", command.clone());
        let before = w.show();
        let path = w
            .store
            .join(before["wiki"]["publications"][0]["path"].as_str().unwrap());
        let bytes = fs::read(&path).unwrap();
        assert_eq!(before["wiki"]["publications"][0]["state"], "pending");
        if interrupt == "revoke" {
            w.apply("revoke","commander",json!({"operation":"revoke","grant":"original-grant","reason":"The scope was withdrawn."}));
            grant(
                &w,
                "replacement-grant",
                json!(["publish"]),
                json!({"kind":"company"}),
            );
        } else if interrupt == "review" {
            let mut late = review(&w, &thread, "proposal", "late-context", "recovery");
            late["review"]["verdict"] = json!("block");
            late["review"]["findings"] = json!([{"id":"late-finding","description":"A new unresolved obligation arrived after preparation.","evidence":[{"reference":"fixture","observation":"The prepared immutable content is unchanged but readiness changed."}]}]);
            w.apply("late-review", "worker-a", late);
        } else {
            w.apply("arrived","worker-b",json!({"operation":"comment","thread":thread,"body":"Arrived after file creation."}));
        }
        db.execute_batch("DROP TRIGGER stop_adoption;").unwrap();
        w.reject("publication", "worker-a", command);
        assert_eq!(fs::read(path).unwrap(), bytes);
        let after = w.show();
        assert_eq!(after["wiki"]["publications"][0]["state"], "superseded");
        assert_eq!(after["wiki"]["publications"][0]["head"], false);
        w.apply("fresh-proposal", "worker-a", proposal(&w, &thread, 0));
        let fresh = publish(&w, &thread, "fresh-proposal");
        let completed = w.apply("fresh-publication", "worker-a", fresh.clone());
        if interrupt == "revoke" {
            w.apply("revoke-replacement","commander",json!({"operation":"revoke","grant":"replacement-grant","reason":"Stop future effects; preserve history."}));
            assert_eq!(completed, w.apply("fresh-publication", "worker-a", fresh));
        }
    }
}

#[test]
fn authenticated_identity_scope_and_single_writer_are_observed_at_the_real_boundary() {
    let mut w = Workspace::new();
    let thread = discuss(&w, "original", "commander", "scope-a");
    let other = discuss(&w, "other", "commander", "scope-b");
    w.apply("proposal", "worker-a", proposal(&w, &thread, 0));
    w.reject(
        "missing-grant",
        "worker-a",
        publish(&w, &thread, "proposal"),
    );
    grant(
        &w,
        "scoped",
        json!(["publish"]),
        json!({"kind":"target","key":"document:scope-a"}),
    );
    w.apply("other-proposal", "worker-a", proposal(&w, &other, 0));
    w.reject(
        "outside-scope",
        "worker-a",
        publish(&w, &other, "other-proposal"),
    );
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .build()
        .into();
    let token = fs::read_to_string(w.credential("worker-a")).unwrap();
    let spoof=agent.post(format!("{}/api/commands",w.endpoint)).header("authorization",format!("Bearer {token}"))
        .send_json(json!({"key":"spoof","actor":"commander","command":{"operation":"revoke","grant":"scoped","reason":"Spoof"}})).unwrap();
    assert_eq!(spoof.status().as_u16(), 422);
    w.reject(
        "worker-grant",
        "worker-a",
        json!({"operation":"revoke","grant":"scoped","reason":"No commander authority"}),
    );
    let admin = super::requests::write(
        w.directory.path(),
        "admin",
        "commander",
        json!({"operation":"comment","thread":thread,"body":"Must not race server"}),
    );
    let output = Command::new(env!("CARGO_BIN_EXE_ac"))
        .args(["workspace", "admin-apply"])
        .arg(&w.store)
        .arg(&admin)
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("active controller"));
    w.stop();
    let output = w
        .command(
            "stopped",
            "worker-a",
            json!({"operation":"comment","thread":thread,"body":"No fallback writer"}),
        )
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("service unavailable"));
    let lock = fs::OpenOptions::new()
        .write(true)
        .open(w.store.join("controller.lock"))
        .unwrap();
    lock.try_lock().unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_ac"))
        .args(["workspace", "serve"])
        .arg(&w.store)
        .arg(w.directory.path().join("assets"))
        .arg(
            w.endpoint
                .trim_start_matches("http://")
                .trim_end_matches("/agent-company"),
        )
        .arg(w.endpoint.trim_end_matches("/agent-company"))
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("administrative writer"));
    let output = Command::new(env!("CARGO_BIN_EXE_ac"))
        .args(["journal", "apply"])
        .arg(&w.store)
        .arg(&admin)
        .output()
        .unwrap();
    assert!(!output.status.success());
    drop(lock);
    success(
        Command::new(env!("CARGO_BIN_EXE_ac"))
            .args(["workspace", "admin-apply"])
            .arg(&w.store)
            .arg(admin)
            .output()
            .unwrap(),
    );
    w.start();
    assert!(
        !w.show()["comments"]
            .as_array()
            .unwrap()
            .iter()
            .any(|c| c["id"] == "stopped")
    );
}

#[test]
fn dispositions_preserve_delivered_verdicts_and_unresolved_findings_cannot_be_outvoted() {
    let w = Workspace::new();
    let thread = discuss(&w, "original", "commander", "review-evidence");
    grant(
        &w,
        "publisher",
        json!(["publish"]),
        json!({"kind":"company"}),
    );
    w.apply("proposal", "worker-a", proposal(&w, &thread, 2));
    w.apply(
        "first-review",
        "worker-a",
        review(&w, &thread, "proposal", "first-context", "intent"),
    );
    w.apply(
        "same-lens",
        "worker-a",
        review(&w, &thread, "proposal", "different-context", "INTENT"),
    );
    w.reject(
        "insufficient-perspectives",
        "worker-a",
        publish(&w, &thread, "proposal"),
    );
    w.apply(
        "second-review",
        "worker-a",
        review(&w, &thread, "proposal", "second-context", "state"),
    );
    let mut blocked = review(&w, &thread, "proposal", "third-context", "recovery");
    blocked["review"]["verdict"] = json!("block");
    blocked["review"]["findings"] = json!([{"id":"recovery-order","description":"Qualify the interrupted recovery observation.","evidence":[{"reference":"fixture","observation":"Initial review did not observe the interruption."}]}]);
    w.apply("blocked-review", "worker-a", blocked);
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    let original: String = db
        .query_row(
            "SELECT document FROM workspace_reviews WHERE id='blocked-review'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    w.reject(
        "cannot-outvote",
        "worker-a",
        publish(&w, &thread, "proposal"),
    );
    let mut dispose = json!({"operation":"dispose","thread":thread,"review":"blocked-review","dispositions":[{"finding":"recovery-order","decision":"act_before_ship","reason":"The missing observation is required before adoption.","resolution":[]}]});
    w.reject("ungranted-disposition", "worker-b", dispose.clone());
    w.apply("pending-disposition", "worker-a", dispose.clone());
    w.reject(
        "still-unresolved",
        "worker-a",
        publish(&w, &thread, "proposal"),
    );
    dispose["dispositions"][0]["resolution"] = json!([{"reference":"fixture rerun","observation":"Observed interruption, restart and unchanged adoption head."}]);
    w.apply("resolved-disposition", "worker-a", dispose);
    w.apply("adoption", "worker-a", publish(&w, &thread, "proposal"));
    let retained: String = db
        .query_row(
            "SELECT document FROM workspace_reviews WHERE id='blocked-review'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(original, retained);
    let view = w.show();
    let reviews = view["wiki"]["proposals"][0]["reviews"].as_array().unwrap();
    let record = reviews
        .iter()
        .find(|r| r["id"] == "blocked-review")
        .unwrap();
    assert_eq!(record["verdict"], "block");
    assert_eq!(record["disposition_history"].as_array().unwrap().len(), 2);
}

fn administer(w: &Workspace, key: &str, acting: Value, command: Value) -> std::process::Output {
    let path = w.directory.path().join(format!("{key}.json"));
    let request = json!({"key":key,"acting":acting,"command":command});
    fs::write(&path, request.to_string()).unwrap();
    let mut apply = Command::new(env!("CARGO_BIN_EXE_ac"));
    apply.args(["workspace", "apply", &w.endpoint]);
    apply.arg(w.credential("administration")).arg(path);
    apply.output().unwrap()
}

#[test]
fn the_administration_key_registers_grants_and_revokes_for_a_named_session_and_nothing_else() {
    const TASK: &str = "ws-request-task";
    let w = Workspace::new();
    w.open();
    let source = w.show()["comments"][0]["source"].clone();
    let register = |id: &str| json!({"operation":"register","session":id,"engine":"codex","provider_session":id,"label":id});
    let grant = json!({"operation":"grant","session":"worker-c","scope":{"kind":"company"},"capabilities":["work"],"source":source,"reason":"Fixture"});
    let receipt = success(administer(&w, "c", json!("worker-a"), register("worker-c")));
    assert_eq!(receipt["actor"], "administration");
    assert_eq!(receipt["acting"], "worker-a");
    success(administer(&w, "c-grant", json!("worker-a"), grant.clone()));
    let granted = w.show()["grants"][0].clone();
    assert_eq!(granted["issuer"], "administration");
    assert_eq!(granted["acting"], "worker-a");
    let revoke = json!({"operation":"revoke","grant":"c-grant","reason":"Fixture"});
    success(administer(&w, "c-revoke", Value::Null, revoke));
    for (key, acting, command) in [
        ("nobody", json!("nobody"), grant.clone()),
        ("reserved", Value::Null, register("administration")),
    ] {
        assert_eq!(administer(&w, key, acting, command).status.code(), Some(2));
    }
    let comment = json!({"operation":"comment","thread":TASK,"body":"Mine"});
    let mut spoken = w.command("spoken", "worker-a", comment);
    let path = w.directory.path().join("spoken.json");
    let mut named: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    named["acting"] = json!("worker-b");
    fs::write(&path, named.to_string()).unwrap();
    let code = spoken.output().unwrap().status.code();
    assert_eq!(code, Some(2), "only the key names another");

    let command = |name: &str| {
        let thread = w.show()["threads"][0].clone();
        let expected = thread["basis"]["task"]["expected"].clone();
        match name {
            "comment" => json!({"operation":"comment","thread":TASK,"body":"Words"}),
            "discuss" => {
                json!({"operation":"discuss","target":{"kind":"task","id":TASK},"body":"Words","session":null})
            }
            "hold" => json!({"operation":"hold","thread":TASK,"seconds":60,"reason":"Fixture"}),
            "take" => json!({"operation":"take","task":TASK,"expected":expected}),
            "assign" => {
                json!({"operation":"assign","thread":TASK,"generation":thread["generation"],"expected":expected,"session":"worker-b","reason":"Fixture"})
            }
            "revise" => {
                json!({"operation":"revise","task":TASK,"expected":expected,"title":"Revised","requirements":"Revised.","consumer":"commander","reason":"Fixture"})
            }
            "cancel" => {
                json!({"operation":"cancel","task":TASK,"expected":expected,"reason":"Fixture"})
            }
            _ => {
                json!({"operation":"open","title":"Second","body":"Words","requirements":"Any.","session":null,"consumer":"commander"})
            }
        }
    };
    let refused = [
        "comment", "discuss", "hold", "take", "assign", "revise", "cancel", "open",
    ];
    for name in refused {
        w.reject(
            &format!("administration-{name}"),
            "administration",
            command(name),
        );
    }
    for name in refused {
        let actor = if name == "take" {
            "worker-a"
        } else {
            "commander"
        };
        w.apply(&format!("own-{name}"), actor, command(name));
    }
}
