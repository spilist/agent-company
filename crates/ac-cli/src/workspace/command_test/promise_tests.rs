use super::*;

fn bound_promise<'a>(view: &'a Value, id: &str) -> &'a Value {
    view["promises"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["id"] == id)
        .unwrap()
}

#[test]
fn promise_and_message_outcomes_are_source_linked_and_resolve_once() {
    let w = Workspace::new();
    let main = start(&w);
    let promise = json!({"operation":"promise","thread":main,"source":"intent","body":"I will verify the first-use journey.","deadline":"1900-12-20T00:00:00Z"});
    w.reject("human-promise", "commander", promise.clone());
    let mut invalid = promise.clone();
    invalid["source"] = json!("commission");
    w.reject("wrong-source", "worker-a", invalid);
    let mut invalid_date = promise.clone();
    invalid_date["deadline"] = json!("next week");
    w.reject("bad-deadline", "worker-a", invalid_date.clone());
    invalid_date["deadline"] = json!("2026-02-30T00:00:00Z");
    w.reject("impossible-deadline", "worker-a", invalid_date);
    w.apply("promise-one", "worker-a", promise);
    let view = w.show();
    assert_eq!(view["promises"][0]["status"], "open");
    assert_eq!(view["promises"][0]["overdue"], true);
    assert_eq!(view["message_outcomes"][0]["source"], "intent");
    assert_eq!(view["message_outcomes"][0]["kind"], "answered");
    assert_eq!(view["message_outcomes"][0]["reference"], "promise-one");
    assert_eq!(
        view["comments"]
            .as_array()
            .unwrap()
            .iter()
            .rfind(|c| c["actor"] == "worker-a")
            .unwrap()["id"],
        "promise-one"
    );
    let original_digest = view["promises"][0]["source_digest"].clone();
    w.apply("amend-promise", "worker-a", json!({"operation":"amend","thread":main,"comment":"promise-one","body":"I will verify the amended journey."}));
    w.apply("amend-source", "commander", json!({"operation":"amend","thread":main,"comment":"intent","body":"Please verify the revised journey."}));
    // Let the scheduler commit its notice before reject compares complete snapshots.
    let amended = crate::delivery::until("overdue promise notice", || {
        let view = w.show();
        bound_promise(&view, "promise-one")["notified_at"]
            .is_string()
            .then_some(view)
    });
    assert_eq!(
        amended["promises"][0]["body"],
        "I will verify the amended journey."
    );
    assert_eq!(amended["promises"][0]["source_digest"], original_digest);
    let resolve = json!({"operation":"resolve_promise","thread":main,"promise":"promise-one","evidence":"0123456789abcdef0123456789abcdef01234567","reason":null});
    let mut fake_evidence = resolve.clone();
    fake_evidence["evidence"] = json!("x");
    w.reject("fake-evidence", "worker-a", fake_evidence);
    w.reject("other-author", "worker-b", resolve.clone());
    w.apply("resolve-one", "worker-a", resolve.clone());
    w.reject("resolve-twice", "worker-a", resolve);
    assert_eq!(w.show()["promises"][0]["status"], "fulfilled");
    assert_eq!(w.show()["promises"][0]["overdue"], false);
    w.apply("outcome-answer", "worker-a", json!({"operation":"message_outcome","thread":main,"source":"intent","kind":"answered","reference":"promise-one"}));
    w.reject("outcome-human", "worker-a", json!({"operation":"message_outcome","thread":main,"source":"intent","kind":"declined","reference":"intent"}));
    let (mission, task) = create_work(&w, &main);
    w.apply("outcome-work", "worker-a", json!({"operation":"message_outcome","thread":main,"source":"intent","kind":"work","reference":task}));
    let reply = |body: &str, source: &str, reason: Value| json!({"operation":"comment","thread":main,"body":body,"in_reply_to":source,"outcome":"declined","reason":reason});
    w.apply(
        "direct-reply",
        "worker-a",
        reply("I cannot do that.", "intent", json!("Service down.")),
    );
    w.reject("no-reason", "worker-a", reply("No.", "intent", Value::Null));
    w.reject(
        "bad-source",
        "worker-a",
        reply("Rolled back.", "direct-reply", json!("Not a request.")),
    );
    let mut command = work(&w, &main, &mission);
    command["in_reply_to"] = json!("intent");
    let direct = w.apply("direct-work", "worker-a", command)["result"]["object"].clone();
    let outcomes = w.show()["message_outcomes"].clone();
    let outcomes: Vec<_> = outcomes
        .as_array()
        .unwrap()
        .iter()
        .map(|o| {
            (
                o["kind"].clone(),
                o["reference"].clone(),
                o["reason"].clone(),
            )
        })
        .collect();
    let row = |kind: &str, reference: Value, reason: Value| (json!(kind), reference, reason);
    assert_eq!(
        outcomes,
        [
            row("answered", json!("promise-one"), Value::Null),
            row("answered", json!("promise-one"), Value::Null),
            row("work", json!(task), Value::Null),
            row("declined", json!("direct-reply"), json!("Service down.")),
            row("work", direct, Value::Null),
        ]
    );
}

#[test]
fn a_matching_outcome_event_closes_only_its_promise() {
    let w = Workspace::new();
    let main = start(&w);
    let (_, task) = create_work(&w, &main);
    w.apply("bind-b", "worker-b", binding(1, "worker-b"));
    w.apply("promise-match", "worker-a", json!({"operation":"promise","thread":main,"source":"intent","body":"I will see the task accepted.","deadline":"2099-12-20T00:00:00Z","outcome_kind":"task","outcome_reference":task,"outcome_phase":"accepted"}));
    // A second promise bound elsewhere must not close with the first. It is overdue when made,
    // which its own write records once.
    w.apply("promise-other", "worker-a", json!({"operation":"promise","thread":main,"source":"intent","body":"I will wait for a comment.","deadline":"1900-12-20T00:00:00Z","outcome_kind":"comment","outcome_reference":"absent-comment"}));
    w.apply("promise-missing", "worker-a", json!({"operation":"promise","thread":main,"source":"intent","body":"I will see the missing task.","deadline":"2099-12-20T00:00:00Z","outcome_kind":"task","outcome_reference":"missing-task","outcome_phase":"accepted"}));
    w.apply("promise-junk", "worker-a", json!({"operation":"promise","thread":main,"source":"intent","body":"I will see an unknown kind.","deadline":"2099-12-20T00:00:00Z","outcome_kind":"job","outcome_reference":"anything"}));
    w.apply("promise-ready", "worker-a", json!({"operation":"promise","thread":main,"source":"intent","body":"I will see the existing comment.","deadline":"2099-12-20T00:00:00Z","outcome_kind":"comment","outcome_reference":"intent"}));
    let view = w.show();
    let notified = bound_promise(&view, "promise-other")["notified_at"].clone();
    assert_eq!(notified.as_str().unwrap().len(), 24);
    let bound = bound_promise(&view, "promise-match");
    assert_eq!(bound["checkable"], true);
    assert_eq!(bound["outcome_holds"], false);
    assert_eq!(bound_promise(&view, "promise-ready")["status"], "open");
    for id in ["promise-missing", "promise-junk"] {
        assert_eq!(bound_promise(&view, id)["status"], "open");
        assert_eq!(bound_promise(&view, id)["checkable"], false);
    }
    w.reject("resolve-missing", "worker-a", json!({"operation":"resolve_promise","thread":main,"promise":"promise-missing","evidence":"missing-task","reason":null}));
    // The matching event: the task reaches the bound phase. The accept
    // write observes it and closes only its promise, leaving the record id
    // as evidence on the closed promise.
    let expected = thread(&w, &task)["basis"]["task"]["expected"].clone();
    let pickup = w.apply(
        "task-take",
        "worker-b",
        json!({"operation":"take","task":task,"expected":expected}),
    );
    let expected = thread(&w, &task)["basis"]["task"]["expected"].clone();
    w.apply("task-report", "worker-b", json!({"operation":"report","task":task,"expected":expected,"sortie":pickup["result"]["key"],"summary":"Fixture verification passed.","evidence":[{"reference":"fixture","observation":"Inspected the result."}]}));
    w.apply("task-accept", "worker-b", json!({"operation":"assess","task":task,"expected":thread(&w, &task)["basis"]["task"]["expected"],"report":"ws-task-report","verdict":"accept","summary":"The named technical consumer observed the result.","evidence":[{"reference":"fixture","observation":"Counterexample: Misattributed text.\nRuled out by comparing original bytes and actor."}]}));
    let view = w.show();
    let bound = bound_promise(&view, "promise-match");
    let other = bound_promise(&view, "promise-other");
    assert_eq!(bound["status"], "fulfilled");
    assert_eq!(bound["evidence"], task);
    // The close leaves a resolution comment naming the record.
    assert_eq!(bound["resolution"], "auto-close-promise-match");
    // The other promise bound elsewhere stays open and uncheckable.
    assert_eq!(other["status"], "open");
    assert_eq!(other["checkable"], false);
    w.reject("rebind-stranger", "worker-b", json!({"operation":"rebind_promise","thread":main,"promise":"promise-other","outcome_kind":"comment","outcome_reference":"intent","outcome_phase":null}));
    w.apply("rebind-other", "worker-a", json!({"operation":"rebind_promise","thread":main,"promise":"promise-other","outcome_kind":"comment","outcome_reference":"intent","outcome_phase":null}));
    // The corrected condition is judged again: no silent close and no second alert.
    let view = w.show();
    let other = bound_promise(&view, "promise-other");
    assert_eq!(other["status"], "open");
    assert_eq!(
        (&other["overdue"], &other["alert"]),
        (&json!(true), &json!(false))
    );
    assert_eq!(other["notified_at"], notified);
    assert_eq!(other["outcome_holds"], true);
    w.apply("resolve-other", "worker-a", json!({"operation":"resolve_promise","thread":main,"promise":"promise-other","evidence":"intent","reason":null}));
    let view = w.show();
    let other = bound_promise(&view, "promise-other");
    assert_eq!(other["status"], "fulfilled");
    assert_eq!(other["evidence"], "intent");
    w.reject("rebind-closed", "worker-a", json!({"operation":"rebind_promise","thread":main,"promise":"promise-other","outcome_kind":"comment","outcome_reference":"intent","outcome_phase":null}));
    assert_eq!(bound_promise(&view, "promise-ready")["status"], "fulfilled");
    // An already closed promise cannot be resolved again.
    w.reject("resolve-after-close", "worker-a", json!({"operation":"resolve_promise","thread":main,"promise":"promise-match","evidence":task,"reason":null}));
}

#[test]
fn the_live_main_closes_a_promise_a_former_main_made_as_main() {
    let w = Workspace::new();
    let main = start(&w);
    let promise = json!({"operation":"promise","thread":main,"source":"intent","body":"I will verify it.","deadline":"2099-12-20T00:00:00Z"});
    w.apply("worker-vow", "worker-b", promise.clone());
    for id in ["kept", "dropped"] {
        w.apply(id, "worker-a", promise.clone());
    }
    let close = |id: &str| json!({"operation":"resolve_promise","thread":main,"promise":id,"evidence":null,"reason":"Decided not to do it."});
    w.reject("not-main-yet", "worker-b", close("kept"));
    w.apply("bind-b", "worker-b", binding(1, "worker-b"));
    w.reject("commander-closes", "commander", close("kept"));
    w.apply("after-tenure", "worker-a", promise.clone());
    w.reject("made-outside-tenure", "worker-b", close("after-tenure"));
    w.reject("rebind-inherited", "worker-b", json!({"operation":"rebind_promise","thread":main,"promise":"kept","outcome_kind":"comment","outcome_reference":"intent","outcome_phase":null}));
    w.apply("close-kept", "worker-b", json!({"operation":"resolve_promise","thread":main,"promise":"kept","evidence":"0123456789abcdef0123456789abcdef01234567","reason":null}));
    w.apply("close-dropped", "worker-b", close("dropped"));
    let view = w.show();
    assert_eq!(bound_promise(&view, "kept")["status"], "fulfilled");
    assert_eq!(bound_promise(&view, "dropped")["status"], "withdrawn");
    let closer = view["comments"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == "close-kept")
        .unwrap();
    assert_eq!(closer["actor"], "worker-b");
    w.apply("own-still", "worker-a", close("after-tenure"));
    w.reject("other-worker", "worker-a", close("worker-vow"));
}

fn git(directory: &std::path::Path, args: &[&str]) -> String {
    let identity = ["-c", "user.name=F", "-c", "user.email=f@example.test"];
    let output = std::process::Command::new("git")
        .arg("-C")
        .arg(directory)
        .args(identity)
        .args(args)
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_INDEX_FILE")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap().trim().to_owned()
}

/// A checkout and the feature commit in it that is not on main.
fn commit_checkout(w: &Workspace) -> (std::path::PathBuf, String) {
    let repo = w.directory.path().join("checkout");
    std::fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-b", "main"]);
    std::fs::write(repo.join("base.txt"), "base\n").unwrap();
    git(&repo, &["add", "base.txt"]);
    git(&repo, &["commit", "-m", "base"]);
    let base = git(&repo, &["rev-parse", "HEAD"]);
    git(&repo, &["checkout", "-b", "feature"]);
    std::fs::write(repo.join("feature.txt"), "feature\n").unwrap();
    git(&repo, &["add", "feature.txt"]);
    git(&repo, &["commit", "-m", "feature"]);
    let feature = git(&repo, &["rev-parse", "HEAD"]);
    git(&repo, &["update-ref", "refs/remotes/origin/main", &base]);
    (repo, feature)
}

#[test]
fn a_commit_not_on_main_stays_open_then_closes_on_main() {
    let w = Workspace::new();
    let main = start(&w);
    let (repo, feature) = commit_checkout(&w);
    // The promise's conversation is about main, so its repository is ac,
    // whose checkout this test maps to the fixture repository.
    std::fs::write(
        w.directory.path().join("repositories.json"),
        json!({"ac": repo}).to_string(),
    )
    .unwrap();
    w.apply("promise-commit", "worker-a", json!({"operation":"promise","thread":main,"source":"intent","body":"I will see the commit on main.","deadline":"2099-12-20T00:00:00Z","outcome_kind":"commit","outcome_reference":feature}));
    let view = w.show();
    let bound = bound_promise(&view, "promise-commit");
    assert_eq!(bound["status"], "open");
    assert_eq!(bound["checkable"], true);
    assert_eq!(bound["outcome_holds"], false);
    // A later write must not silently close it: the commit is known to the
    // checkout but is not an ancestor of origin/main yet.
    w.apply(
        "later-note",
        "commander",
        json!({"operation":"comment","thread":main,"body":"A later note."}),
    );
    let view = w.show();
    let bound = bound_promise(&view, "promise-commit");
    assert_eq!(bound["status"], "open");
    assert_eq!(bound["outcome_holds"], false);
    // Once the commit enters main, the next write closes only its promise.
    git(&repo, &["update-ref", "refs/remotes/origin/main", &feature]);
    w.apply(
        "merged-note",
        "commander",
        json!({"operation":"comment","thread":main,"body":"Merged."}),
    );
    let view = w.show();
    let bound = bound_promise(&view, "promise-commit");
    assert_eq!(bound["status"], "fulfilled");
    assert_eq!(bound["evidence"], feature);
    assert_eq!(bound["resolution"], "auto-close-promise-commit");
    std::fs::write(
        w.directory.path().join("repositories.json"),
        json!({"ac": w.directory.path().join("absent")}).to_string(),
    )
    .unwrap();
    w.apply("promise-missing", "worker-a", json!({"operation":"promise","thread":main,"source":"intent","body":"I will see a commit with no checkout.","deadline":"2099-12-20T00:00:00Z","outcome_kind":"commit","outcome_reference":feature}));
    let view = w.show();
    let missing = bound_promise(&view, "promise-missing");
    assert_eq!(missing["status"], "open");
    assert_eq!(missing["checkable"], false);
    std::fs::write(
        w.directory.path().join("repositories.json"),
        json!({"ac": repo}).to_string(),
    )
    .unwrap();
    w.apply("promise-unknown", "worker-a", json!({"operation":"promise","thread":main,"source":"intent","body":"I will see an unknown commit.","deadline":"2099-12-20T00:00:00Z","outcome_kind":"commit","outcome_reference":"0123456789abcdef0123456789abcdef01234567"}));
    let view = w.show();
    let unknown = bound_promise(&view, "promise-unknown");
    assert_eq!(unknown["status"], "open");
    assert_eq!(unknown["checkable"], false);
}

#[test]
fn an_owed_reply_is_resolved_only_by_its_owner_with_a_reason_and_for_the_current_text() {
    let w = Workspace::new();
    let main = start(&w);
    let owed = || {
        let owed = w.show()["owed_replies"].clone();
        let mut rows = owed.as_array().unwrap().iter();
        rows.find(|o| o["thread"] == main).cloned()
    };
    let resolve = |owed: &Value, reason: &str| json!({"operation":"resolve_reply","thread":main,"source":owed["comment"],"digest":owed["digest"],"reason":reason});
    let say = |key: &str, actor: &str| {
        w.apply(
            key,
            actor,
            json!({"operation":"comment","thread":main,"body":key}),
        )
    };
    let first = owed().unwrap();
    say("other-reply", "worker-b");
    assert!(owed().is_some());
    w.reject(
        "other-resolve",
        "worker-b",
        resolve(&first, "No reply needed"),
    );
    w.reject("empty-resolve", "worker-a", resolve(&first, " "));
    say("later-commander", "commander");
    w.reject(
        "stale-resolve",
        "worker-a",
        resolve(&first, "No reply needed"),
    );
    let second = owed().unwrap();
    assert_eq!(second["comment"], "later-commander");
    say("owner-reply", "worker-a");
    assert!(owed().is_none());
    let correct = |key: &str| {
        w.apply(
            key,
            "commander",
            json!({"operation":"amend","thread":main,"comment":"later-commander","body":key}),
        )
    };
    correct("correct-second");
    let corrected = owed().unwrap();
    assert_eq!(corrected["comment"], "later-commander");
    w.reject(
        "stale-version",
        "worker-a",
        resolve(&second, "No reply needed"),
    );
    w.apply(
        "resolve-corrected",
        "worker-a",
        resolve(&corrected, "Informational"),
    );
    assert!(owed().is_none());
    correct("correct-again");
    assert!(owed().is_some());
}
