use super::*;
use std::process::Command;

const AUTHORITY: &str = "lacks authority";
const CONSUMER: &str = "must be the consumer";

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

fn refuse(w: &Workspace, key: &str, actor: &str, command: Value, reason: &str) {
    let before = (entries(w).len(), w.show()["journal"]["tasks"].clone());
    let output = w.command(key, actor, command).output().unwrap();
    assert!(!output.status.success(), "{key} was accepted");
    let text = String::from_utf8_lossy(&output.stderr).into_owned()
        + &String::from_utf8_lossy(&output.stdout);
    assert!(text.contains(reason), "{key}: {text}");
    assert_eq!(
        before,
        (entries(w).len(), w.show()["journal"]["tasks"].clone()),
        "{key} changed the journal"
    );
}

fn inbox_tasks(w: &Workspace, who: &str) -> Vec<String> {
    let out = Command::new(env!("CARGO_BIN_EXE_ac"))
        .args(["workspace", "inbox"])
        .arg(&w.endpoint)
        .arg(w.credential(who))
        .arg(who)
        .output()
        .unwrap();
    let view: Value = serde_json::from_slice(&out.stdout).unwrap();
    view["journal"]["tasks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["id"].as_str().unwrap().to_owned())
        .collect()
}

fn entries(w: &Workspace) -> Vec<Value> {
    w.show()["journal"]["entries"].as_array().unwrap().clone()
}

fn rework_to_acceptance(w: &Workspace, id: &str, judge: &str) {
    let first = take(w, &format!("{id}-first"), "worker-a", id);
    report(
        w,
        &format!("{id}-wrong"),
        "worker-a",
        id,
        &first["key"],
        "Wrong result: nothing was delivered.",
    );
    w.apply(
        &format!("{id}-reject"),
        judge,
        assess(w, id, &format!("ws-{id}-wrong"), "reject"),
    );
    let again = take(w, &format!("{id}-second"), "worker-a", id);
    assert_eq!(again["verdict"]["verdict"], "reject", "{again}");
    report(
        w,
        &format!("{id}-fixed"),
        "worker-a",
        id,
        &again["key"],
        "Corrected: the result is delivered.",
    );
    w.apply(
        &format!("{id}-accept"),
        judge,
        assess(w, id, &format!("ws-{id}-fixed"), "accept"),
    );
    assert_eq!(task(w, id)["state"]["phase"], "accepted");
}

#[test]
fn a_designated_reviewer_rejects_and_accepts_the_same_task_while_no_main_is_bound() {
    let w = Workspace::new();
    session(&w, "reviewer-1");
    session(&w, "reviewer-2");
    let id = open(&w, "result", "worker-a", "reviewer-1");
    let stalled = open(&w, "stalled", "worker-b", "commander");
    grant(
        &w,
        "worker-a-work",
        "worker-a",
        &id,
        json!(["work", "assess"]),
    );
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
    grant(&w, "worker-b-work", "worker-b", &stalled, json!(["work"]));
    let held = take(&w, "stalled-take", "worker-b", &stalled);
    w.apply("stalled-wait","worker-b",json!({"operation":"wait","task":stalled,"expected":basis(&w,&stalled),"sortie":held["key"],"reason":"Waiting for the commander.","resume_when":"The commander answers.","uncertain":false}));
    let setup = entries(&w).len();
    let stalled_before = task(&w, &stalled);

    let first = take(&w, "first-take", "worker-a", &id);
    report(
        &w,
        "first-report",
        "worker-a",
        &id,
        &first["key"],
        "Wrong result: nothing was delivered.",
    );
    refuse(
        &w,
        "stranger",
        "reviewer-2",
        assess(&w, &id, "ws-first-report", "accept"),
        CONSUMER,
    );
    refuse(
        &w,
        "author",
        "worker-a",
        assess(&w, &id, "ws-first-report", "accept"),
        CONSUMER,
    );
    w.apply(
        "reject",
        "reviewer-1",
        assess(&w, &id, "ws-first-report", "reject"),
    );
    assert_eq!(task(&w, &id)["state"]["phase"], "ready");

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
    let accept = assess(&w, &id, "ws-second-report", "accept");
    let receipt = w.apply("accept", "reviewer-1", accept.clone());
    let recorded = entries(&w).len();
    assert_eq!(
        w.apply("accept", "reviewer-1", accept.clone())["result"],
        receipt["result"]
    );
    assert_eq!(
        entries(&w).len(),
        recorded,
        "a replayed reply writes nothing"
    );
    let settled = task(&w, &id);
    refuse(&w, "again", "reviewer-1", accept, "phase must allow accept");
    assert_eq!(task(&w, &id), settled);

    assert_eq!(settled["state"]["phase"], "accepted");
    let verdicts: Vec<_> = settled["assessments"]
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
    let actors: std::collections::BTreeSet<String> = entries(&w)[setup..]
        .iter()
        .map(|e| e["request"]["actor"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(
        actors,
        ["reviewer-1".to_owned(), "worker-a".to_owned()].into()
    );
    assert_eq!(
        task(&w, &stalled),
        stalled_before,
        "the stopped task is untouched"
    );

    let reach = [
        json!({"operation":"cancel","task":id,"expected":basis(&w,&id),"reason":"Not mine."}),
        json!({"operation":"revise","task":stalled,"expected":basis(&w,&stalled),"title":"Mine","requirements":"Mine.","consumer":"reviewer-1","reason":"Not mine."}),
        json!({"operation":"commission","role":"main","sessions":["reviewer-1"],"scope":{"kind":"company"},"capabilities":["manage"],"source":w.show()["comments"][0]["source"],"reason":"Self-appointed."}),
        json!({"operation":"grant","session":"reviewer-1","scope":{"kind":"company"},"capabilities":["manage","publish"],"source":w.show()["comments"][0]["source"],"reason":"Self-granted."}),
    ];
    for (n, command) in reach.into_iter().enumerate() {
        refuse(&w, &format!("reach-{n}"), "reviewer-1", command, AUTHORITY);
    }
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
    let stale = assess(&w, &id, "ws-first-report", "reject");
    w.apply("correct","commander",json!({"operation":"revise","task":id,"expected":basis(&w,&id),"title":"moved","requirements":"The delivered result is correct.","consumer":"reviewer-2","reason":"The reviewer is reassigned."}));
    refuse(
        &w,
        "stale",
        "reviewer-1",
        stale,
        "Expected task revision and generation must match",
    );
    let second = take(&w, "second-take", "worker-a", &id);
    report(
        &w,
        "second-report",
        "worker-a",
        &id,
        &second["key"],
        "Corrected result.",
    );
    refuse(
        &w,
        "former",
        "reviewer-1",
        assess(&w, &id, "ws-second-report", "accept"),
        CONSUMER,
    );
    w.apply("revoke","commander",json!({"operation":"revoke","grant":"reviewer-2-assess","reason":"The designation is cancelled."}));
    refuse(
        &w,
        "revoked",
        "reviewer-2",
        assess(&w, &id, "ws-second-report", "accept"),
        AUTHORITY,
    );
    assert_eq!(task(&w, &id)["state"]["phase"], "reported");
    grant(&w, "reviewer-2-again", "reviewer-2", &id, json!(["assess"]));
    w.apply(
        "accept",
        "reviewer-2",
        assess(&w, &id, "ws-second-report", "accept"),
    );
    assert_eq!(task(&w, &id)["state"]["phase"], "accepted");
}

#[test]
fn a_role_designation_waits_for_its_seat_while_a_personal_designation_finishes() {
    let w = Workspace::new();
    session(&w, "main-1");
    session(&w, "main-2");
    session(&w, "reviewer-1");
    let by_role = open(&w, "by-role", "worker-a", "main-1");
    let source = w.show()["comments"][0]["source"].clone();
    for (key, who) in [("main-1", "main-1"), ("main-2", "main-2")] {
        w.apply(&format!("assess-{key}"),"commander",json!({"operation":"grant","session":who,"scope":{"kind":"company"},"capabilities":["assess"],"source":source,"reason":"Judging outside the seat."}));
    }
    let seat = |key: &str, who: &str| {
        w.apply(key,"commander",json!({"operation":"commission","role":"main","sessions":[who],"scope":{"kind":"company"},"capabilities":["manage","assess"],"source":source,"reason":"Fixture main."}));
        w.apply(&format!("bind-{key}"),who,json!({"operation":"bind","commission":key,"generation":0,"session":who,"reason":"Fixture main.","evidence":[{"reference":"fixture","observation":"Enrolled."}]}));
    };
    seat("seat-1", "main-1");
    let personal = open(&w, "personal", "worker-a", "reviewer-1");
    grant(
        &w,
        "worker-a-role",
        "worker-a",
        &by_role,
        json!(["work", "assess"]),
    );
    grant(
        &w,
        "worker-a-personal",
        "worker-a",
        &personal,
        json!(["work"]),
    );
    grant(
        &w,
        "reviewer-1-assess",
        "reviewer-1",
        &personal,
        json!(["assess"]),
    );
    let role_take = take(&w, "role-take", "worker-a", &by_role);
    report(
        &w,
        "role-report",
        "worker-a",
        &by_role,
        &role_take["key"],
        "Delivered for the role.",
    );

    w.apply("seat-ends","commander",json!({"operation":"revoke_commission","commission":"seat-1","reason":"The main session ended."}));
    for (key, who, reason) in [
        ("old-main", "main-1", CONSUMER),
        ("other", "main-2", CONSUMER),
        ("author", "worker-a", CONSUMER),
    ] {
        refuse(
            &w,
            key,
            who,
            assess(&w, &by_role, "ws-role-report", "accept"),
            reason,
        );
    }
    assert_eq!(
        inbox_tasks(&w, "main-1"),
        Vec::<String>::new(),
        "a vacant seat has no judge to show"
    );
    rework_to_acceptance(&w, &personal, "reviewer-1");
    assert_eq!(
        task(&w, &by_role)["state"]["phase"],
        "reported",
        "the role task waits for its seat"
    );

    seat("seat-2", "main-2");
    refuse(
        &w,
        "old-main-again",
        "main-1",
        assess(&w, &by_role, "ws-role-report", "accept"),
        CONSUMER,
    );
    assert_eq!(inbox_tasks(&w, "main-2"), [by_role.clone()]);
    assert_eq!(inbox_tasks(&w, "main-1"), Vec::<String>::new());
    w.apply(
        "successor",
        "main-2",
        assess(&w, &by_role, "ws-role-report", "accept"),
    );
    assert_eq!(task(&w, &by_role)["state"]["phase"], "accepted");
}

#[test]
fn a_reviewer_finds_the_report_to_judge_in_its_inbox_only_while_designation_and_grant_hold() {
    let w = Workspace::new();
    session(&w, "reviewer-1");
    session(&w, "reviewer-2");
    let id = open(&w, "found", "worker-a", "reviewer-1");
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
    let none = Vec::<String>::new();
    let first = take(&w, "first-take", "worker-a", &id);
    assert_eq!(
        inbox_tasks(&w, "reviewer-1"),
        none,
        "nothing to judge before a report"
    );
    report(
        &w,
        "first-report",
        "worker-a",
        &id,
        &first["key"],
        "Wrong result.",
    );
    assert_eq!(inbox_tasks(&w, "reviewer-1"), [id.clone()]);
    assert_eq!(
        inbox_tasks(&w, "reviewer-2"),
        none,
        "a granted session that is not the designee"
    );
    assert_eq!(
        inbox_tasks(&w, "worker-a"),
        [id.clone()],
        "the author's own route is unchanged"
    );
    w.apply(
        "revoke",
        "commander",
        json!({"operation":"revoke","grant":"reviewer-1-assess","reason":"Designation cancelled."}),
    );
    assert_eq!(
        inbox_tasks(&w, "reviewer-1"),
        none,
        "a revoked grant hides it"
    );
    grant(&w, "reviewer-1-again", "reviewer-1", &id, json!(["assess"]));
    assert_eq!(inbox_tasks(&w, "reviewer-1"), [id.clone()]);
    w.apply(
        "reject",
        "reviewer-1",
        assess(&w, &id, "ws-first-report", "reject"),
    );
    assert_eq!(
        inbox_tasks(&w, "reviewer-1"),
        none,
        "a rejected report is no longer waiting on the judge"
    );
    let second = take(&w, "second-take", "worker-a", &id);
    report(
        &w,
        "second-report",
        "worker-a",
        &id,
        &second["key"],
        "Corrected.",
    );
    assert_eq!(inbox_tasks(&w, "reviewer-1"), [id.clone()]);
    w.apply("correct","commander",json!({"operation":"revise","task":id,"expected":basis(&w,&id),"title":"found","requirements":"The delivered result is correct.","consumer":"reviewer-2","reason":"The reviewer is reassigned."}));
    assert_eq!(
        inbox_tasks(&w, "reviewer-1"),
        none,
        "a corrected designation moves it away"
    );
    let third = take(&w, "third-take", "worker-a", &id);
    report(
        &w,
        "third-report",
        "worker-a",
        &id,
        &third["key"],
        "Corrected again.",
    );
    assert_eq!(inbox_tasks(&w, "reviewer-2"), [id.clone()]);
    assert_eq!(inbox_tasks(&w, "reviewer-1"), none);
    w.apply(
        "accept",
        "reviewer-2",
        assess(&w, &id, "ws-third-report", "accept"),
    );
    assert_eq!(inbox_tasks(&w, "reviewer-2"), none);
}
