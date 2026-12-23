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
    let (_, task) = create_work(&w, &main);
    w.apply("outcome-work", "worker-a", json!({"operation":"message_outcome","thread":main,"source":"intent","kind":"work","reference":task}));
    assert_eq!(w.show()["message_outcomes"].as_array().unwrap().len(), 3);
}

#[test]
fn a_wrong_outcome_condition_stays_open_and_visible() {
    let w = Workspace::new();
    let main = start(&w);
    // A condition naming a task that does not exist: it cannot be judged,
    // so it stays open and the board shows it as uncheckable.
    w.apply("promise-wrong", "worker-a", json!({"operation":"promise","thread":main,"source":"intent","body":"I will verify the bound task.","deadline":"2099-12-20T00:00:00Z","outcome_kind":"task","outcome_reference":"missing-task","outcome_phase":"accepted"}));
    let view = w.show();
    let promise = &view["promises"][0];
    assert_eq!(promise["status"], "open");
    assert_eq!(promise["checkable"], false);
    assert_eq!(promise["outcome_holds"], false);
    // Resolving with that reference is refused while the condition is wrong.
    w.reject("resolve-wrong", "worker-a", json!({"operation":"resolve_promise","thread":main,"promise":"promise-wrong","evidence":"missing-task","reason":null}));
    assert_eq!(w.show()["promises"][0]["status"], "open");
    // An unknown kind is likewise stored and stays open and uncheckable.
    w.apply("promise-kind", "worker-a", json!({"operation":"promise","thread":main,"source":"intent","body":"I will verify an unknown kind.","deadline":"2099-12-20T00:00:00Z","outcome_kind":"job","outcome_reference":"anything"}));
    let view = w.show();
    let kind = bound_promise(&view, "promise-kind");
    assert_eq!(kind["status"], "open");
    assert_eq!(kind["checkable"], false);
    // A later write must not silently close either wrong condition.
    w.apply(
        "later-note",
        "commander",
        json!({"operation":"comment","thread":main,"body":"A later note."}),
    );
    let view = w.show();
    assert_eq!(bound_promise(&view, "promise-wrong")["status"], "open");
    assert_eq!(bound_promise(&view, "promise-kind")["status"], "open");
}

#[test]
fn a_matching_outcome_event_closes_only_its_promise() {
    let w = Workspace::new();
    let main = start(&w);
    let (_, task) = create_work(&w, &main);
    w.apply("bind-b", "worker-b", binding(1, "worker-b"));
    w.apply("promise-match", "worker-a", json!({"operation":"promise","thread":main,"source":"intent","body":"I will see the task accepted.","deadline":"2099-12-20T00:00:00Z","outcome_kind":"task","outcome_reference":task,"outcome_phase":"accepted"}));
    // A second promise bound elsewhere must not close with the first.
    w.apply("promise-other", "worker-a", json!({"operation":"promise","thread":main,"source":"intent","body":"I will wait for a comment.","deadline":"2099-12-20T00:00:00Z","outcome_kind":"comment","outcome_reference":"absent-comment"}));
    let view = w.show();
    let bound = bound_promise(&view, "promise-match");
    assert_eq!(bound["checkable"], true);
    assert_eq!(bound["outcome_holds"], false);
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
    w.apply("rebind-other", "worker-a", json!({"operation":"rebind_promise","thread":main,"promise":"promise-other","outcome_kind":"comment","outcome_reference":"intent","outcome_phase":null}));
    assert_eq!(bound_promise(&w.show(), "promise-other")["status"], "open");
    w.apply(
        "next-write",
        "commander",
        json!({"operation":"comment","thread":main,"body":"One more note."}),
    );
    let view = w.show();
    let other = bound_promise(&view, "promise-other");
    assert_eq!(other["status"], "fulfilled");
    assert_eq!(other["evidence"], "intent");
    // An already closed promise cannot be resolved again.
    w.reject("resolve-after-close", "worker-a", json!({"operation":"resolve_promise","thread":main,"promise":"promise-match","evidence":task,"reason":null}));
}

#[test]
fn rebinding_a_condition_rejudges_without_duplicate_alert_or_silent_close() {
    let w = Workspace::new();
    let main = start(&w);
    w.apply("promise-rebind", "worker-a", json!({"operation":"promise","thread":main,"source":"intent","body":"I will verify after the fix.","deadline":"1900-12-20T00:00:00Z","outcome_kind":"task","outcome_reference":"missing-task","outcome_phase":"accepted"}));
    // The creation write itself is at or after the deadline, so it records
    // the single notification. A later write must keep the first one.
    assert_eq!(w.show()["promises"][0]["overdue"], true);
    let first_notification = w.show()["promises"][0]["notified_at"].clone();
    assert!(!first_notification.is_null());
    assert_eq!(first_notification.as_str().unwrap().len(), 24);
    w.apply(
        "later-note",
        "commander",
        json!({"operation":"comment","thread":main,"body":"A later note."}),
    );
    assert_eq!(w.show()["promises"][0]["notified_at"], first_notification);
    assert_eq!(w.show()["promises"][0]["alert"], false);
    // Fix the wrong condition: the promise stays open (no silent close),
    // keeps its notification (no duplicate alert), and is rejudged.
    w.reject("rebind-other", "worker-b", json!({"operation":"rebind_promise","thread":main,"promise":"promise-rebind","outcome_kind":"comment","outcome_reference":"later-note","outcome_phase":null}));
    w.apply("fix-condition", "worker-a", json!({"operation":"rebind_promise","thread":main,"promise":"promise-rebind","outcome_kind":"comment","outcome_reference":"later-note","outcome_phase":null}));
    let view = w.show();
    let promise = &view["promises"][0];
    assert_eq!(promise["status"], "open");
    assert_eq!(promise["notified_at"], first_notification);
    assert_eq!(promise["checkable"], true);
    assert_eq!(promise["outcome_holds"], true);
    // The fixed condition can now be resolved; the closed promise cannot be rebound.
    w.apply("resolve-fixed", "worker-a", json!({"operation":"resolve_promise","thread":main,"promise":"promise-rebind","evidence":"later-note","reason":null}));
    w.reject("rebind-closed", "worker-a", json!({"operation":"rebind_promise","thread":main,"promise":"promise-rebind","outcome_kind":"comment","outcome_reference":"later-note","outcome_phase":null}));
}

#[test]
fn a_rebound_matching_outcome_stays_open_then_closes_on_the_next_write() {
    let w = Workspace::new();
    let main = start(&w);
    w.apply("promise-late", "worker-a", json!({"operation":"promise","thread":main,"source":"intent","body":"I will see the later note.","deadline":"2099-12-20T00:00:00Z","outcome_kind":"comment","outcome_reference":"not-yet-written"}));
    // Fixing the condition is not itself a silent close: the rebind write
    // leaves the promise open even though the comment already exists.
    w.apply(
        "write-note",
        "commander",
        json!({"operation":"comment","thread":main,"body":"The later note."}),
    );
    let view = w.show();
    let late = bound_promise(&view, "promise-late");
    // not-yet-written never existed, so it stays open and uncheckable.
    assert_eq!(late["status"], "open");
    assert_eq!(late["checkable"], false);
    w.apply("fix-to-note", "worker-a", json!({"operation":"rebind_promise","thread":main,"promise":"promise-late","outcome_kind":"comment","outcome_reference":"write-note","outcome_phase":null}));
    let view = w.show();
    let late = bound_promise(&view, "promise-late");
    // The rebind write itself must not close it.
    assert_eq!(late["status"], "open");
    assert_eq!(late["outcome_holds"], true);
    // The next write observes the exactly matching record and closes it.
    w.apply(
        "after-fix",
        "commander",
        json!({"operation":"comment","thread":main,"body":"One more note."}),
    );
    let view = w.show();
    let late = bound_promise(&view, "promise-late");
    assert_eq!(late["status"], "fulfilled");
    assert_eq!(late["evidence"], "write-note");
}

#[test]
fn explicit_replies_and_work_atomically_record_outcomes() {
    let w = Workspace::new();
    let main = start(&w);
    w.apply("direct-reply", "worker-a", json!({"operation":"comment","thread":main,"body":"I cannot do that because the service is unavailable.","in_reply_to":"intent","outcome":"declined","reason":"The service is unavailable."}));
    let view = w.show();
    assert_eq!(
        view["message_outcomes"][0]["reason"],
        "The service is unavailable."
    );
    assert_eq!(view["message_outcomes"][0]["kind"], "declined");
    w.reject("no-reason", "worker-a", json!({"operation":"comment","thread":main,"body":"No.","in_reply_to":"intent","outcome":"declined"}));
    assert_eq!(view["message_outcomes"][0]["reference"], "direct-reply");
    w.reject("bad-source", "worker-a", json!({"operation":"comment","thread":main,"body":"This must roll back.","in_reply_to":"direct-reply"}));
    assert!(
        !w.show()["comments"]
            .as_array()
            .unwrap()
            .iter()
            .any(|c| c["id"] == "bad-source")
    );
    let mission = w.apply("goal-direct", "worker-a", interpret(&w, &main))["result"]["object"]
        .as_str()
        .unwrap()
        .to_string();
    let mut command = work(&w, &main, &mission);
    command["in_reply_to"] = json!("intent");
    let task = w.apply("direct-work", "worker-a", command)["result"]["object"].clone();
    let view = w.show();
    assert_eq!(view["message_outcomes"][1]["kind"], "work");
    assert_eq!(view["message_outcomes"][1]["reference"], task);
}

#[test]
fn owed_reply_follows_the_conversation_owner_and_requires_reason_to_resolve() {
    let w = Workspace::new();
    let main = start(&w);
    let debt = |view: Value| {
        view["owed_replies"]
            .as_array()
            .unwrap()
            .iter()
            .any(|o| o["thread"] == main)
    };
    assert!(debt(w.show()));
    let owed = w.show()["owed_replies"]
        .as_array()
        .unwrap()
        .iter()
        .find(|o| o["thread"] == main)
        .unwrap()
        .clone();
    let (source, digest) = (owed["comment"].clone(), owed["digest"].clone());
    w.apply(
        "other-reply",
        "worker-b",
        json!({"operation":"comment","thread":main,"body":"Another session spoke."}),
    );
    assert!(debt(w.show()));
    w.reject(
        "other-resolve",
        "worker-b",
        json!({"operation":"resolve_reply","thread":main,"source":source,"digest":digest,"reason":"No reply needed"}),
    );
    w.reject(
        "empty-resolve",
        "worker-a",
        json!({"operation":"resolve_reply","thread":main,"source":source,"digest":digest,"reason":" "}),
    );
    w.apply("owner-resolve", "worker-a", json!({"operation":"resolve_reply","thread":main,"source":source,"digest":digest,"reason":"This is an informational notice."}));
    assert!(!debt(w.show()));
    w.apply(
        "another-human",
        "commander",
        json!({"operation":"comment","thread":main,"body":"Please answer this."}),
    );
    assert!(debt(w.show()));
    w.apply(
        "owner-reply",
        "worker-a",
        json!({"operation":"comment","thread":main,"body":"Here is the answer."}),
    );
    assert!(!debt(w.show()));
}

#[test]
fn resolve_is_fenced_against_new_posts_and_corrections_restore_debt() {
    let w = Workspace::new();
    let main = start(&w);
    let owed = |view: Value| {
        view["owed_replies"]
            .as_array()
            .unwrap()
            .iter()
            .find(|o| o["thread"] == main)
            .cloned()
    };
    let first = owed(w.show()).unwrap();
    w.apply(
        "later-commander",
        "commander",
        json!({"operation":"comment","thread":main,"body":"A later request."}),
    );
    w.reject("stale-resolve", "worker-a", json!({"operation":"resolve_reply","thread":main,"source":first["comment"],"digest":first["digest"],"reason":"The earlier message needs no reply."}));
    let second = owed(w.show()).unwrap();
    assert_eq!(second["comment"], "later-commander");
    w.apply(
        "answer-second",
        "worker-a",
        json!({"operation":"comment","thread":main,"body":"Answer."}),
    );
    assert!(owed(w.show()).is_none());
    w.apply("correct-second", "commander", json!({"operation":"amend","thread":main,"comment":"later-commander","body":"A revised request."}));
    let corrected = owed(w.show()).unwrap();
    assert_eq!(corrected["comment"], "later-commander");
    assert_ne!(corrected["digest"], second["digest"]);
    w.reject("stale-version", "worker-a", json!({"operation":"resolve_reply","thread":main,"source":second["comment"],"digest":second["digest"],"reason":"Earlier version needed no response."}));
    w.apply("resolve-corrected", "worker-a", json!({"operation":"resolve_reply","thread":main,"source":corrected["comment"],"digest":corrected["digest"],"reason":"This correction is informational."}));
    assert!(owed(w.show()).is_none());
    w.apply("correct-again", "commander", json!({"operation":"amend","thread":main,"comment":"later-commander","body":"A further revision."}));
    assert!(owed(w.show()).is_some());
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

/// A checkout with main at `base` and a feature commit `feature` not on main.
fn commit_checkout(w: &Workspace) -> (std::path::PathBuf, String, String) {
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
    (repo, base, feature)
}

#[test]
fn a_commit_not_on_main_stays_open_then_closes_on_main() {
    let w = Workspace::new();
    let main = start(&w);
    let (repo, base, feature) = commit_checkout(&w);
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
    assert_eq!(base.len(), 40);
}

#[test]
fn a_commit_already_on_main_closes_only_after_the_binding_write() {
    let w = Workspace::new();
    let main = start(&w);
    let (repo, _base, feature) = commit_checkout(&w);
    git(&repo, &["update-ref", "refs/remotes/origin/main", &feature]);
    std::fs::write(
        w.directory.path().join("repositories.json"),
        json!({"ac": repo}).to_string(),
    )
    .unwrap();
    w.apply("promise-landed", "worker-a", json!({"operation":"promise","thread":main,"source":"intent","body":"I will see the landed commit.","deadline":"2099-12-20T00:00:00Z","outcome_kind":"commit","outcome_reference":feature}));
    // The binding write itself does not close it.
    let view = w.show();
    let bound = bound_promise(&view, "promise-landed");
    assert_eq!(bound["status"], "open");
    assert_eq!(bound["outcome_holds"], true);
    // The next write observes the exactly matching outcome and closes it.
    w.apply(
        "later-note",
        "commander",
        json!({"operation":"comment","thread":main,"body":"A later note."}),
    );
    let view = w.show();
    let bound = bound_promise(&view, "promise-landed");
    assert_eq!(bound["status"], "fulfilled");
    assert_eq!(bound["evidence"], feature);
}

#[test]
fn a_commit_without_a_checkout_or_git_answer_stays_uncheckable() {
    let w = Workspace::new();
    let main = start(&w);
    let (repo, _base, feature) = commit_checkout(&w);
    // No checkout for ac: the mapped folder does not exist.
    std::fs::write(
        w.directory.path().join("repositories.json"),
        json!({"ac": w.directory.path().join("absent")}).to_string(),
    )
    .unwrap();
    w.apply("promise-missing", "worker-a", json!({"operation":"promise","thread":main,"source":"intent","body":"I will see a commit with no checkout.","deadline":"2099-12-20T00:00:00Z","outcome_kind":"commit","outcome_reference":feature}));
    let view = w.show();
    let bound = bound_promise(&view, "promise-missing");
    assert_eq!(bound["status"], "open");
    assert_eq!(bound["checkable"], false);
    // Resolving with that reference is refused while the condition is wrong.
    w.reject("resolve-missing", "worker-a", json!({"operation":"resolve_promise","thread":main,"promise":"promise-missing","evidence":feature,"reason":null}));
    assert_eq!(w.show()["promises"][0]["status"], "open");
    // With a checkout but a commit the checkout does not know, git cannot
    // answer either, so it stays open and uncheckable.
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
