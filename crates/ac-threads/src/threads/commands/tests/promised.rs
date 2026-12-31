use super::*;

fn shown(w: &Store) -> Value {
    let threads = threads::all(&w.db).unwrap();
    let promises = promises::project(&w.db, &threads).unwrap();
    let outcomes = promises::outcomes(&w.db, &threads).unwrap();
    json!({"promises":promises,"message_outcomes":outcomes})
}

#[test]
fn promise_and_message_outcomes_are_source_linked_and_resolve_once() {
    let w = Store::new();
    let main = w.start(&EVERY);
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
    let view = shown(&w);
    assert_eq!(view["promises"][0]["status"], "open");
    assert_eq!(view["promises"][0]["overdue"], true);
    assert_eq!(view["message_outcomes"][0]["source"], "intent");
    assert_eq!(view["message_outcomes"][0]["kind"], "answered");
    assert_eq!(view["message_outcomes"][0]["reference"], "promise-one");
    assert_eq!(
        w.text("SELECT id FROM workspace_comments WHERE actor='worker-a' ORDER BY sequence DESC"),
        "promise-one"
    );
    let original_digest = view["promises"][0]["source_digest"].clone();
    w.apply("amend-promise", "worker-a", json!({"operation":"amend","thread":main,"comment":"promise-one","body":"I will verify the amended journey."}));
    w.apply("amend-source", "commander", json!({"operation":"amend","thread":main,"comment":"intent","body":"Please verify the revised journey."}));
    let amended = shown(&w);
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
    assert_eq!(shown(&w)["promises"][0]["status"], "fulfilled");
    assert_eq!(shown(&w)["promises"][0]["overdue"], false);
    w.apply("outcome-answer", "worker-a", json!({"operation":"message_outcome","thread":main,"source":"intent","kind":"answered","reference":"promise-one"}));
    w.reject("outcome-human", "worker-a", json!({"operation":"message_outcome","thread":main,"source":"intent","kind":"declined","reference":"intent"}));
    let mission = w.goal(&main);
    let task = w.apply("work", "worker-a", w.work(&main, &mission))["result"]["object"].clone();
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
    let mut command = w.work(&main, &mission);
    command["in_reply_to"] = json!("intent");
    let direct = w.apply("direct-work", "worker-a", command)["result"]["object"].clone();
    let outcomes = shown(&w)["message_outcomes"].clone();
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

fn bound<'a>(v: &'a Value, id: &str) -> &'a Value {
    let rows = v["promises"].as_array().unwrap();
    rows.iter().find(|p| p["id"] == id).unwrap()
}

#[test]
fn an_existing_comment_closes_its_promise_on_the_next_write() {
    let w = Store::new();
    let main = w.start(&EVERY);
    let mission = w.goal(&main);
    let task = w.apply("work", "worker-a", w.work(&main, &mission))["result"]["object"].clone();
    w.apply("bind-b", "worker-b", json!({"operation":"bind","commission":"commission","generation":1,"session":"worker-b","reason":"f","evidence":[{"reference":"f","observation":"ok"}]}));
    w.apply("p-task", "worker-a", json!({"operation":"promise","thread":main,"source":"intent","body":"Wait for acceptance.","deadline":"2099-12-20T00:00:00Z","outcome_kind":"task","outcome_reference":task,"outcome_phase":"accepted"}));
    w.apply("p-other", "worker-a", json!({"operation":"promise","thread":main,"source":"intent","body":"o","deadline":"1900-12-20T00:00:00Z","outcome_kind":"comment","outcome_reference":"absent"}));
    w.apply("p-miss", "worker-a", json!({"operation":"promise","thread":main,"source":"intent","body":"x","deadline":"2099-12-20T00:00:00Z","outcome_kind":"task","outcome_reference":"missing","outcome_phase":"accepted"}));
    w.apply("p-junk", "worker-a", json!({"operation":"promise","thread":main,"source":"intent","body":"j","deadline":"2099-12-20T00:00:00Z","outcome_kind":"job","outcome_reference":"any"}));
    w.apply("p-ready", "worker-a", json!({"operation":"promise","thread":main,"source":"intent","body":"r","deadline":"2099-12-20T00:00:00Z","outcome_kind":"comment","outcome_reference":"intent"}));
    let view = shown(&w);
    let notified = bound(&view, "p-other")["notified_at"].clone();
    assert_eq!(notified.as_str().unwrap().len(), 24);
    assert_eq!(bound(&view, "p-ready")["status"], "open");
    for id in ["p-miss", "p-junk"] {
        assert_eq!(bound(&view, id)["status"], "open");
        assert_eq!(bound(&view, id)["checkable"], false);
    }
    w.reject("no-miss", "worker-a", json!({"operation":"resolve_promise","thread":main,"promise":"p-miss","evidence":"missing","reason":null}));
    let next = json!({"operation":"comment","thread":main,"body":"Next."});
    w.apply("next", "worker-a", next);
    let view = shown(&w);
    assert_eq!(bound(&view, "p-ready")["status"], "fulfilled");
    let pending = bound(&view, "p-task");
    assert_eq!(pending["status"], "open");
    assert_eq!(pending["checkable"], true);
    assert_eq!(pending["outcome_holds"], false);
    let p = bound(&view, "p-other");
    assert_eq!(p["status"], "open");
    assert_eq!(p["checkable"], false);
    let rebind = json!({"operation":"rebind_promise","thread":main,"promise":"p-other","outcome_kind":"comment","outcome_reference":"intent","outcome_phase":null});
    w.reject("rebind-b", "worker-b", rebind.clone());
    w.apply("rebind-a", "worker-a", rebind.clone());
    let p = bound(&shown(&w), "p-other").clone();
    assert_eq!(p["status"], "open");
    assert_eq!(p["overdue"], true);
    assert_eq!(p["alert"], false);
    assert_eq!(p["notified_at"], notified);
    assert_eq!(p["outcome_holds"], true);
    w.apply("resolve-o", "worker-a", json!({"operation":"resolve_promise","thread":main,"promise":"p-other","evidence":"intent","reason":null}));
    let view = shown(&w);
    let p = bound(&view, "p-other");
    assert_eq!(p["status"], "fulfilled");
    assert_eq!(p["evidence"], "intent");
    w.reject("rebind-closed", "worker-a", rebind);
    assert_eq!(bound(&view, "p-ready")["status"], "fulfilled");
}

#[test]
fn the_live_main_closes_a_promise_a_former_main_made_as_main() {
    let w = Store::new();
    let say = json!({"operation":"discuss","target":{"kind":"main"},"body":"Own.","session":null});
    let made = w.apply("intent", "commander", say);
    let main = made["result"]["thread"].as_str().unwrap().to_owned();
    let p = json!({"operation":"promise","thread":main,"source":"intent","body":"v","deadline":"2099-12-20T00:00:00Z"});
    w.apply("before", "worker-a", p.clone());
    w.apply("commission", "commander", json!({"operation":"commission","role":"main","sessions":["worker-a","worker-b"],"scope":{"kind":"company"},"capabilities":EVERY,"source":w.source(),"reason":"f"}));
    w.apply("bind-a", "worker-a", json!({"operation":"bind","commission":"commission","generation":0,"session":"worker-a","reason":"f","evidence":[{"reference":"f","observation":"ok"}]}));
    w.apply("vow-b", "worker-b", p.clone());
    w.apply("kept", "worker-a", p.clone());
    w.apply("dropped", "worker-a", p.clone());
    let close = |id: &str| json!({"operation":"resolve_promise","thread":main,"promise":id,"evidence":null,"reason":"Dropped."});
    w.reject("not-main", "worker-b", close("kept"));
    w.apply("bind-b", "worker-b", json!({"operation":"bind","commission":"commission","generation":1,"session":"worker-b","reason":"f","evidence":[{"reference":"f","observation":"ok"}]}));
    w.reject("commander", "commander", close("kept"));
    w.reject("pre-tenure", "worker-b", close("before"));
    w.apply("after", "worker-a", p);
    w.reject("post-tenure", "worker-b", close("after"));
    w.apply("wait", "worker-a", json!({"operation":"promise","thread":main,"source":"intent","body":"Wait for a comment.","deadline":"1900-12-20T00:00:00Z","outcome_kind":"comment","outcome_reference":"absent-comment"}));
    w.reject("rebind-after", "worker-b", json!({"operation":"rebind_promise","thread":main,"promise":"wait","outcome_kind":"comment","outcome_reference":"intent","outcome_phase":null}));
    w.reject("rebind-inh", "worker-b", json!({"operation":"rebind_promise","thread":main,"promise":"kept","outcome_kind":"comment","outcome_reference":"intent","outcome_phase":null}));
    w.apply("close-kept", "worker-b", json!({"operation":"resolve_promise","thread":main,"promise":"kept","evidence":"0123456789abcdef0123456789abcdef01234567","reason":null}));
    w.apply("close-drop", "worker-b", close("dropped"));
    let view = shown(&w);
    assert_eq!(bound(&view, "kept")["status"], "fulfilled");
    assert_eq!(bound(&view, "dropped")["status"], "withdrawn");
    assert_eq!(bound(&view, "wait")["status"], "open");
    assert_eq!(bound(&view, "wait")["outcome_reference"], "absent-comment");
    let q = "SELECT actor FROM workspace_comments WHERE id='close-kept'";
    assert_eq!(w.text(q), "worker-b");
    w.apply("own-after", "worker-a", close("after"));
    w.apply("own-before", "worker-a", close("before"));
    w.reject("other", "worker-a", close("vow-b"));
}
