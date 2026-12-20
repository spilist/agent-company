//! A task finishes through a pre-designated, separate reviewer while no main is bound: a wrong
//! report is rejected, the same task is taken again by the same worker and corrected, and the
//! reviewer accepts. Designation, correction, revocation and a lost reply are observed through the
//! real server and the real `ac workspace key` credentials of an isolated store.
use super::*;

fn session(w: &Workspace, id: &str) {
    w.apply(&format!("register-{id}"),"commander",json!({"operation":"register","session":id,"engine":"codex","provider_session":format!("fixture-{id}"),"label":id}));
    assert!(
        Command::new(env!("CARGO_BIN_EXE_ac"))
            .args(["workspace", "key"])
            .arg(&w.store)
            .arg(id)
            .output()
            .unwrap()
            .status
            .success()
    );
}

fn grant(w: &Workspace, key: &str, who: &str, task: &str, capabilities: Value) {
    let source = w.show()["comments"][0]["source"].clone();
    w.apply(key,"commander",json!({"operation":"grant","session":who,"scope":{"kind":"target","key":format!("task:{task}")},"capabilities":capabilities,"source":source,"reason":"Approved for this one goal."}));
}

fn open(w: &Workspace, key: &str, worker: &str, consumer: &str) -> String {
    w.apply(key,"commander",json!({"operation":"open","title":key,"body":"Deliver the result.","requirements":"The delivered result is correct.","session":worker,"consumer":consumer}));
    format!("ws-{key}-task")
}

fn task(w: &Workspace, id: &str) -> Value {
    w.show()["journal"]["tasks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == id)
        .unwrap()
        .clone()
}

fn basis(w: &Workspace, id: &str) -> Value {
    let t = task(w, id);
    json!({"mission_revision":1,"revision":t["state"]["revision"],"generation":t["state"]["generation"]})
}

fn take(w: &Workspace, key: &str, who: &str, id: &str) -> Value {
    w.apply(
        key,
        who,
        json!({"operation":"take","task":id,"expected":basis(w, id)}),
    )["result"]
        .clone()
}

fn report(w: &Workspace, key: &str, who: &str, id: &str, sortie: &Value, summary: &str) {
    w.apply(key,who,json!({"operation":"report","task":id,"expected":basis(w,id),"sortie":sortie,"summary":summary,"evidence":[{"reference":"fixture","observation":summary}]}));
}

fn assess(w: &Workspace, id: &str, report: &str, verdict: &str) -> Value {
    json!({"operation":"assess","task":id,"expected":basis(w,id),"report":report,"verdict":verdict,"summary":format!("{verdict} by the designated reviewer"),"evidence":[{"reference":"fixture","observation":"Counterexample: The first report claims a result it does not hold.\nRuled out by reading the corrected report."}]})
}

fn entries(w: &Workspace) -> Vec<Value> {
    w.show()["journal"]["entries"].as_array().unwrap().clone()
}

#[test]
fn a_designated_reviewer_rejects_and_accepts_the_same_task_while_no_main_is_bound() {
    let w = Workspace::new();
    session(&w, "reviewer-1");
    session(&w, "reviewer-2");
    let id = open(&w, "result", "worker-a", "reviewer-1");
    let stalled = open(&w, "stalled", "worker-b", "commander");
    grant(&w, "worker-a-work", "worker-a", &id, json!(["work"]));
    grant(
        &w,
        "reviewer-1-assess",
        "reviewer-1",
        &id,
        json!(["assess"]),
    );
    grant(&w, "worker-b-work", "worker-b", &stalled, json!(["work"]));

    // Another task stops with its worker; it is not this result's concern.
    let held = take(&w, "stalled-take", "worker-b", &stalled);
    w.apply("stalled-wait","worker-b",json!({"operation":"wait","task":stalled,"expected":basis(&w,&stalled),"sortie":held["key"],"reason":"Waiting for the commander.","resume_when":"The commander answers.","uncertain":false}));
    let setup = entries(&w).len();

    // No main was ever bound: the board still names the reviewer as the judge.
    let first = take(&w, "first-take", "worker-a", &id);
    report(
        &w,
        "first-report",
        "worker-a",
        &id,
        &first["key"],
        "Wrong result: nothing was delivered.",
    );
    assert_eq!(task(&w, &id)["state"]["phase"], "reported");
    // A session that is not the designated reviewer, even if registered, cannot judge.
    w.reject(
        "stranger",
        "reviewer-2",
        assess(&w, &id, "ws-first-report", "accept"),
    );
    w.reject(
        "author",
        "worker-a",
        assess(&w, &id, "ws-first-report", "accept"),
    );
    w.apply(
        "reject",
        "reviewer-1",
        assess(&w, &id, "ws-first-report", "reject"),
    );
    assert_eq!(task(&w, &id)["state"]["phase"], "ready");

    // The same request is taken again by the same worker, with the verdict delivered to it.
    let again = take(&w, "second-take", "worker-a", &id);
    assert_eq!(again["verdict"]["verdict"], "reject", "{again}");
    report(
        &w,
        "second-report",
        "worker-a",
        &id,
        &again["key"],
        "Corrected: the result is delivered.",
    );
    // A replayed lost reply changes nothing; a new key against the settled report is refused.
    let accept = assess(&w, &id, "ws-second-report", "accept");
    let receipt = w.apply("accept", "reviewer-1", accept.clone());
    assert_eq!(
        w.apply("accept", "reviewer-1", accept.clone())["result"],
        receipt["result"]
    );
    w.reject("again", "reviewer-1", accept);

    let done = task(&w, &id);
    assert_eq!(done["state"]["phase"], "accepted");
    let verdicts: Vec<_> = done["assessments"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| (a["verdict"].clone(), a["consumer"].clone()))
        .collect();
    assert_eq!(
        verdicts,
        [
            (json!("reject"), json!("reviewer-1")),
            (json!("accept"), json!("reviewer-1"))
        ]
    );
    // After setup only the worker and the reviewer wrote to the journal: no commander, no main.
    let actors: std::collections::BTreeSet<String> = entries(&w)[setup..]
        .iter()
        .map(|e| e["request"]["actor"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(
        actors,
        ["reviewer-1".to_owned(), "worker-a".to_owned()].into()
    );
    assert_eq!(
        w.show()["journal"]["tasks"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|t| t["state"]["phase"] == "waiting")
            .count(),
        1
    );
    assert_eq!(
        task(&w, &stalled)["state"]["phase"],
        "waiting",
        "the stopped task is untouched"
    );

    // The reviewer judges; it does not gain the officer's acts.
    let reach = [
        json!({"operation":"cancel","task":stalled,"expected":basis(&w,&stalled),"reason":"Not mine."}),
        json!({"operation":"revise","task":id,"expected":basis(&w,&id),"title":"Mine","requirements":"Mine.","consumer":"reviewer-1","reason":"Not mine."}),
        json!({"operation":"release","slug":"ac","destination":"production","expected":"none","revision":"0123456789abcdef0123456789abcdef01234567"}),
        json!({"operation":"commission","role":"main","sessions":["reviewer-1"],"scope":{"kind":"company"},"capabilities":["manage"],"source":w.show()["comments"][0]["source"],"reason":"Self-appointed."}),
    ];
    for (n, command) in reach.into_iter().enumerate() {
        w.reject(&format!("reach-{n}"), "reviewer-1", command);
    }
    assert_eq!(task(&w, &id)["state"]["phase"], "accepted");
}

#[test]
fn a_correction_or_revoked_designation_stops_the_old_reviewer_and_the_new_one_finishes() {
    let w = Workspace::new();
    session(&w, "reviewer-1");
    session(&w, "reviewer-2");
    let id = open(&w, "moved", "worker-a", "reviewer-1");
    grant(&w, "worker-a-work", "worker-a", &id, json!(["work"]));
    grant(
        &w,
        "reviewer-1-assess",
        "reviewer-1",
        &id,
        json!(["assess"]),
    );
    grant(
        &w,
        "reviewer-2-assess",
        "reviewer-2",
        &id,
        json!(["assess"]),
    );
    let first = take(&w, "first-take", "worker-a", &id);
    report(
        &w,
        "first-report",
        "worker-a",
        &id,
        &first["key"],
        "Wrong result.",
    );
    // A stale reading of the basis is refused even by the designated reviewer.
    let stale = assess(&w, &id, "ws-first-report", "reject");
    // The commander corrects the designation: the report returns to ready under the new revision.
    w.apply("correct","commander",json!({"operation":"revise","task":id,"expected":basis(&w,&id),"title":"moved","requirements":"The delivered result is correct.","consumer":"reviewer-2","reason":"The reviewer is reassigned."}));
    w.reject("stale", "reviewer-1", stale);
    let second = take(&w, "second-take", "worker-a", &id);
    report(
        &w,
        "second-report",
        "worker-a",
        &id,
        &second["key"],
        "Corrected result.",
    );
    // The former reviewer is no longer the consumer; a revoked grant stops the new one as well.
    w.reject(
        "former",
        "reviewer-1",
        assess(&w, &id, "ws-second-report", "accept"),
    );
    w.apply("revoke","commander",json!({"operation":"revoke","grant":"reviewer-2-assess","reason":"The designation is cancelled."}));
    w.reject(
        "revoked",
        "reviewer-2",
        assess(&w, &id, "ws-second-report", "accept"),
    );
    assert_eq!(
        task(&w, &id)["state"]["phase"],
        "reported",
        "the report waits, not accepted by anyone"
    );
    grant(&w, "reviewer-2-again", "reviewer-2", &id, json!(["assess"]));
    w.apply(
        "accept",
        "reviewer-2",
        assess(&w, &id, "ws-second-report", "accept"),
    );
    assert_eq!(task(&w, &id)["state"]["phase"], "accepted");
}
