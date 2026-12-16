use super::*;

fn read(w: &Workspace, thread: &str, actor: &str, key: &str) {
    w.apply(key, actor, json!({"operation":"acknowledge","thread":thread,"comment":"intent","digest":w.show()["comments"][0]["source"]["snapshot"]}));
}

#[test]
fn handoff_legacy_acknowledgement_without_a_digest_keeps_the_message_pending() {
    let w = Workspace::new();
    let thread = start(&w);
    read(&w, &thread, "worker-a", "legacy-read");
    w.apply("bind-b", "worker-b", binding(1, "worker-b"));
    let db = Connection::open(w.store.join("journal.sqlite3")).unwrap();
    let changed = db.execute(
        "UPDATE workspace_requests SET request=json_remove(request,'$.command.digest') WHERE key='legacy-read'",
        [],
    ).unwrap();
    assert_eq!(changed, 1);
    let view = w.show();
    assert_eq!(
        view["delivery"]["pending"][0]["commander"],
        json!(["intent"])
    );
    assert_eq!(view["owed_replies"][0]["session"], "worker-b");
}

#[test]
fn handoff_preserves_exact_receipts_and_separate_reply_debt() {
    let w = Workspace::new();
    let thread = start(&w);
    read(&w, &thread, "worker-a", "read");
    w.apply("bind-b", "worker-b", binding(1, "worker-b"));
    let view = w.show();
    assert_eq!(view["delivery"]["pending"], json!([]));
    assert_eq!(view["main_brief"]["waiting_delivery"], json!([]));
    assert_eq!(view["comments"][0]["acknowledged_by"], json!(["worker-a"]));
    assert_eq!(view["owed_replies"][0]["session"], "worker-b");
    w.apply(
        "reply",
        "worker-b",
        json!({"operation":"comment","thread":thread,"body":"Understood."}),
    );
    w.apply("return-a", "worker-a", binding(2, "worker-a"));
    let view = w.show();
    assert_eq!(view["delivery"]["pending"], json!([]));
    assert_eq!(view["owed_replies"], json!([]));
    w.apply("edit","commander",json!({"operation":"amend","thread":thread,"comment":"intent","body":"Please verify the changed text."}));
    w.apply("return-b", "worker-b", binding(3, "worker-b"));
    let view = w.show();
    assert_eq!(
        view["delivery"]["pending"][0]["commander"],
        json!(["intent"])
    );
    assert_eq!(
        view["owed_replies"][0]["body"],
        "Please verify the changed text."
    );
}

#[test]
fn handoff_refuses_worker_evidence_even_if_that_worker_previously_held_main() {
    let w = Workspace::new();
    let thread = start(&w);
    w.apply("bind-b", "worker-b", binding(1, "worker-b"));
    read(&w, &thread, "worker-a", "worker-read");
    w.apply(
        "worker-message",
        "worker-a",
        json!({"operation":"comment","thread":thread,"body":"Working."}),
    );
    let view = w.show();
    assert_eq!(view["owed_replies"][0]["session"], "worker-b");
    assert_eq!(
        view["delivery"]["pending"][0]["commander"],
        json!(["intent"])
    );
    w.apply("revoke","commander",json!({"operation":"revoke_commission","commission":"commission","reason":"Replace the holder."}));
    w.apply(
        "during-vacancy",
        "commander",
        json!({"operation":"comment","thread":thread,"body":"New instruction."}),
    );
    w.apply("next","commander",json!({"operation":"commission","role":"main","sessions":["worker-b"],"scope":{"kind":"company"},"capabilities":["manage"],"source":view["comments"][0]["source"],"reason":"Second commission."}));
    let mut bind = binding(0, "worker-b");
    bind["commission"] = json!("next");
    w.apply("again", "worker-b", bind);
    assert_eq!(
        w.show()["delivery"]["pending"][0]["commander"],
        json!(["intent", "during-vacancy"])
    );
}

#[test]
fn handoff_keeps_reasoned_resolution_until_the_commander_changes_the_text() {
    let w = Workspace::new();
    let thread = start(&w);
    let digest = w.show()["comments"][0]["source"]["snapshot"].clone();
    w.apply("resolution","worker-a",json!({"operation":"resolve_reply","thread":thread,"source":"intent","digest":digest,"reason":"Acknowledged in person."}));
    w.apply("bind-b", "worker-b", binding(1, "worker-b"));
    let view = w.show();
    assert_eq!(view["owed_replies"], json!([]));
    assert_eq!(view["main_brief"]["instructions"][0]["standing"], "valid");
    w.apply("decline", "worker-b", json!({"operation":"comment","thread":thread,"body":"I cannot do this.","in_reply_to":"intent","outcome":"declined","reason":"Scope unavailable."}));
    assert_eq!(
        w.show()["main_brief"]["instructions"][0]["standing"],
        "superseded"
    );
    w.apply(
        "edit",
        "commander",
        json!({"operation":"amend","thread":thread,"comment":"intent","body":"Changed my mind."}),
    );
    let view = w.show();
    assert_eq!(view["owed_replies"][0]["body"], "Changed my mind.");
    assert_eq!(view["main_brief"]["instructions"][0]["standing"], "valid");
}

#[test]
fn handoff_requires_matching_attempt_identity() {
    let w = Workspace::new();
    let thread = start(&w);
    w.apply("reporter","commander",json!({"operation":"register","session":"reporter","engine":"watch","provider_session":"fixture-reporter","label":"Reporter"}));
    let db = Connection::open(w.store.join("journal.sqlite3")).unwrap();
    db.execute_batch(
        "BEGIN;
         WITH RECURSIVE numbers(n) AS (SELECT 1 UNION ALL SELECT n+1 FROM numbers WHERE n<7)
         INSERT INTO workspace_comments(id,thread,actor,body,recorded_at,source,digest)
             SELECT 'auto-'||n,thread,'reporter','event',recorded_at,source,'digest-'||n
             FROM workspace_comments,numbers WHERE id='intent';
         INSERT INTO workspace_acknowledgements(session,comment,recorded_at)
             SELECT 'worker-a',id,recorded_at FROM workspace_comments WHERE actor='reporter';
         INSERT INTO workspace_deliveries(id,thread,session,generation,document,sent_at)
             SELECT c.id,c.thread,t.session,t.generation,
                json_object('id',c.id,'thread',c.thread,'session',t.session,'generation',t.generation,
                  'provider_session','fixture-worker-a',
                  'messages',json_array(json_object('id',c.id,'digest',c.digest))),c.recorded_at
             FROM workspace_comments c JOIN workspace_threads t ON t.id=c.thread WHERE c.actor='reporter';
         COMMIT;",
    ).unwrap();
    w.apply("bind-b", "worker-b", binding(1, "worker-b"));
    let view = w.show();
    assert_eq!(
        view["delivery"]["pending"],
        json!([{"session":"worker-b","thread":thread,"count":1,"commander":["intent"]}])
    );
    // Each contradictory document must leave the underlying comment eligible.
    db.execute_batch(
        "UPDATE workspace_deliveries SET document=json_set(document,'$.id','other') WHERE id='auto-1';
         UPDATE workspace_deliveries SET document=json_set(document,'$.session','worker-b') WHERE id='auto-2';
         UPDATE workspace_deliveries SET document=json_set(document,'$.provider_session','other') WHERE id='auto-3';
         UPDATE workspace_deliveries SET document=json_set(document,'$.generation',17) WHERE id='auto-4';
         UPDATE workspace_deliveries SET document=json_set(document,'$.thread','other') WHERE id='auto-5';
         UPDATE workspace_deliveries SET document=json_set(document,'$.messages[0].digest','other') WHERE id='auto-6';",
    ).unwrap();
    assert_eq!(w.show()["delivery"]["pending"][0]["count"], 7);
}

#[test]
fn handoff_rejects_a_worker_attempt_with_a_former_mains_generation_offset() {
    let w = Workspace::new();
    let id = start(&w);
    w.apply("bind-b", "worker-b", binding(1, "worker-b"));
    w.apply("assign-a", "worker-b", json!({"operation":"assign","thread":id,"session":"worker-a","generation":thread(&w,&id)["generation"],"reason":"Explicit worker route"}));
    // A used to be main exactly one bind ago. On return, A's latest worker
    // generation is also exactly one behind. The return fence distinguishes them.
    let db = Connection::open(w.store.join("journal.sqlite3")).unwrap();
    db.execute_batch(
        "INSERT INTO workspace_acknowledgements(session,comment,recorded_at)
             SELECT 'worker-a',id,recorded_at FROM workspace_comments WHERE id='intent';
         INSERT INTO workspace_deliveries(id,thread,session,generation,document,sent_at)
             SELECT 'worker-read',c.thread,t.session,t.generation,
                json_object('id','worker-read','thread',c.thread,'session',t.session,'generation',t.generation,
                  'provider_session','fixture-worker-a',
                  'messages',json_array(json_object('id',c.id,'digest',c.digest))),c.recorded_at
             FROM workspace_comments c JOIN workspace_threads t ON t.id=c.thread WHERE c.id='intent';",
    ).unwrap();
    w.apply("back", "worker-b", json!({"operation":"return_thread","thread":id,"session":"worker-a","generation":thread(&w,&id)["generation"]}));
    let view = w.show();
    assert_eq!(
        view["delivery"]["pending"],
        json!([{"session":"worker-b","thread":id,"count":1,"commander":["intent"]}])
    );
    assert!(view["delivery"]["prior_main"].is_null());
    // Main's own attempt after the return is on the new route, so it still
    // counts for the next main; only the return's generation separates the two.
    db.execute_batch(
        "INSERT INTO workspace_acknowledgements(session,comment,recorded_at)
             SELECT 'worker-b',id,recorded_at FROM workspace_comments WHERE id='intent';
         INSERT INTO workspace_deliveries(id,thread,session,generation,document,sent_at)
             SELECT 'main-read',c.thread,t.session,t.generation,
                json_object('id','main-read','thread',c.thread,'session',t.session,'generation',t.generation,
                  'provider_session','fixture-worker-b',
                  'messages',json_array(json_object('id',c.id,'digest',c.digest))),c.recorded_at
             FROM workspace_comments c JOIN workspace_threads t ON t.id=c.thread WHERE c.id='intent';",
    ).unwrap();
    w.apply("rebind-a", "worker-a", binding(2, "worker-a"));
    let prior = &w.show()["delivery"]["prior_main"]["intent"];
    assert_eq!(
        (&prior["session"], &prior["attempt"]),
        (&json!("worker-b"), &json!("main-read"))
    );
}
