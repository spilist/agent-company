use super::*;

fn ask(w: &Workspace, thread: &str, key: &str, respondent: &str) -> Value {
    let basis = w.show()["threads"][0]["basis"].clone();
    w.apply(key, "worker-c", json!({"operation":"question","thread":thread,"basis":basis,"body":format!("{key}?"),"options":[],"respondent":respondent,"affects":[],"supersedes":null}))["result"].clone()
}

fn answer(w: &Workspace, thread: &str, actor: &str, key: &str, question: &str, asked: &Value) {
    w.apply(key, actor, json!({"operation":"answer","thread":thread,"question":question,"basis":asked["response_basis"],"body":format!("Body of {key}")}));
}

/// The incident of 2026-12-18: answers the previous main had received, and answers it
/// wrote itself, were typed to its successor one by one. An answer the previous main
/// never received must still reach the successor.
/// One answer per fact the evidence query passes, all on a worker's conversation. The
/// attempts are written as the claim writes them; `log` is a request log position.
#[test]
fn handoff_counts_an_answer_only_when_main_duty_received_its_current_text() {
    let (w, _stand, thread) = started(vec![]);
    main_and_worker(&w, &thread);
    let rows = ["hand-in", "hand-late", "log-bind", "log-revoke", "log-sent", "log-hook", "old-seen", "none"];
    for row in rows {
        let asked = ask(&w, &thread, &format!("asks-{row}"), "commander");
        answer(&w, &thread, "commander", row, &format!("asks-{row}"), &asked);
    }
    let read = |key: &str, row: &str| {
        let digest: String = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap()
            .query_row("SELECT digest FROM workspace_comments WHERE id=?1", [row], |r| r.get(0)).unwrap();
        w.apply(key, "worker-c", json!({"operation":"acknowledge","thread":thread,"comment":row,"digest":digest}));
    };
    read("read-in-tenure", "hand-in");
    let source = w.show()["comments"][0]["source"].clone();
    w.apply("worker-a-grant", "commander", json!({"operation":"grant","session":"worker-a","scope":{"kind":"target","key":format!("task:{thread}")},"capabilities":["work"],"source":source,"reason":"Second worker"}));
    let crossing = ask(&w, &thread, "asks-crossing", "worker-a");
    rotate_main(&w, || {});
    answer(&w, &thread, "worker-a", "crossing", "asks-crossing", &crossing);
    let next = w.show()["delivery"]["pending"].clone();
    let next = next.as_array().unwrap().iter().find(|p| p["thread"] == thread && p["session"] == "worker-e").unwrap();
    assert!(next["messages"].as_array().unwrap().iter().any(|m| m["id"] == "crossing"), "{next}");
    read("read-after-relief", "hand-late");
    let attempt = |row: &str, log: &str, seen: bool, hook: bool| {
        sql(&w, &format!(
            "INSERT OR IGNORE INTO workspace_acknowledgements(session,comment,recorded_at,amendment) VALUES ('worker-c','{row}','then',0);
             INSERT INTO workspace_deliveries(id,thread,session,generation,document,sent_at,seen_at)
             SELECT 'attempt-{row}',c.thread,'worker-c',t.generation,json_patch(
                 json_object('id','attempt-{row}','thread',c.thread,'session','worker-c','generation',t.generation,
                   'provider_session','fixture-c','messages',json_array(json_object('id',c.id,'digest',c.digest))),
                 json_object('log',{log},'hook',{hook})),'then',{seen}
             FROM workspace_comments c JOIN workspace_threads t ON t.id=c.thread WHERE c.id='{row}'",
            hook = if hook { "json('true')" } else { "NULL" },
            seen = if seen { "'then'" } else { "NULL" },
        ));
    };
    let at = |key: &str| format!("(SELECT sequence FROM workspace_requests WHERE key='{key}')");
    attempt("log-bind", &at("main-binding"), true, false);
    attempt("log-revoke", &at("revoke-main-duty"), true, false);
    attempt("log-sent", &at("read-in-tenure"), false, false);
    attempt("log-hook", &at("read-in-tenure"), false, true);
    attempt("old-seen", "NULL", true, false);
    let sent_to = |main: &str| {
        let view = w.show();
        let all = view["delivery"]["pending"].as_array().unwrap();
        let mine = all.iter().find(|p| p["thread"] == thread && p["session"] == main).unwrap();
        mine["commander"].clone()
    };
    let pending = || sent_to("worker-e");
    // In tenure: a hand acknowledgement, a seen claim from the bind's own position on, a hook claim
    // and, while the conversation is unmoved, an attempt recorded before claims carried a position.
    assert_eq!(pending(), json!(["hand-late", "log-revoke", "log-sent", "none"]));
    // Another assignment moves the conversation: the earlier attempt no longer proves its route.
    let assign = |key: &str, session: &str| {
        let t = w.show()["threads"][0].clone();
        w.apply(key, "worker-e", json!({"operation":"assign","thread":thread,"generation":t["generation"],"expected":t["basis"]["task"]["expected"],"session":session,"reason":"Moved"}));
    };
    assign("to-a", "worker-a");
    let moved = json!(["hand-late", "log-revoke", "log-sent", "old-seen", "none"]);
    assert_eq!(pending(), moved);
    // Assigned to the former main itself, its receipts as main still count and no other does.
    assign("to-c", "worker-c");
    assert_eq!(pending(), moved);
    // A later main's unobserved send does not hide the receipt an earlier main recorded.
    sql(&w, &format!(
        "INSERT INTO workspace_acknowledgements(session,comment,recorded_at,amendment) VALUES ('worker-e','hand-in','then',0);
         INSERT INTO workspace_deliveries(id,thread,session,generation,document,sent_at)
         SELECT 'unseen-by-e',c.thread,'worker-e',t.generation,json_object('id','unseen-by-e','thread',c.thread,
             'session','worker-e','generation',t.generation,'provider_session','fixture-e','log',{},
             'messages',json_array(json_object('id',c.id,'digest',c.digest))),'then'
         FROM workspace_comments c JOIN workspace_threads t ON t.id=c.thread WHERE c.id='hand-in'", at("bind-e")));
    w.apply("revoke-e", "commander", json!({"operation":"revoke_commission","commission":"commission-e","reason":"Rotate again"}));
    let source = w.show()["comments"][0]["source"].clone();
    w.apply("commission-a", "commander", json!({"operation":"commission","role":"main","sessions":["worker-a"],"scope":{"kind":"company"},"capabilities":["manage"],"source":source,"reason":"Third main"}));
    w.apply("bind-a", "worker-a", json!({"operation":"bind","commission":"commission-a","generation":0,"session":"worker-a","reason":"Third main active","evidence":[{"reference":"fixture","observation":"Registered"}]}));
    assert_eq!(sent_to("worker-a"), moved);
    // Returned to main, the unobserved send is still no receipt; seen and hook claims are.
    let t = w.show()["threads"][0].clone();
    w.apply("back", "worker-a", json!({"operation":"return_thread","thread":thread,"session":"worker-c","generation":t["generation"]}));
    let returned = sent_to("worker-a");
    let has = |row: &str| returned.as_array().unwrap().iter().any(|id| id == row);
    assert!(has("log-sent") && has("hand-late") && has("none"), "{returned}");
    assert!(!has("hand-in") && !has("log-bind") && !has("log-hook"), "{returned}");
}
