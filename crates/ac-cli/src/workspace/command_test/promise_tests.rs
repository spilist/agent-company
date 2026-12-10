use super::*;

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
        view["comments"].as_array().unwrap().last().unwrap()["id"],
        "promise-one"
    );
    let original_digest = view["promises"][0]["source_digest"].clone();
    w.apply("amend-promise", "worker-a", json!({"operation":"amend","thread":main,"comment":"promise-one","body":"I will verify the amended journey."}));
    w.apply("amend-source", "commander", json!({"operation":"amend","thread":main,"comment":"intent","body":"Please verify the revised journey."}));
    let amended = w.show();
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
