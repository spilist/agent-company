use super::independent_result_test::{
    AUTHORITY, CONSUMER, assess, basis, grant, open, refuse, report, session, take,
};
use super::*;
use std::process::Command;

pub(super) fn inbox_tasks(w: &Workspace, who: &str) -> Vec<String> {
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
    assert_eq!(inbox_tasks(&w, "reviewer-1"), std::slice::from_ref(&id));
    let blocked = || w.show()["home"]["blocked"].clone();
    assert_eq!(blocked(), json!([]), "a judge who can act is not blocked");
    let next = w.show()["next"].clone();
    assert_eq!(
        [&next["action"], &next["actor"], &next["task"]],
        ["assess", "reviewer-1", &id]
    );
    assert_eq!(
        inbox_tasks(&w, "reviewer-2"),
        none,
        "a granted session that is not the designee"
    );
    assert_eq!(
        inbox_tasks(&w, "worker-a"),
        std::slice::from_ref(&id),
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
    refuse(
        &w,
        "revoked",
        "reviewer-1",
        assess(&w, &id, "ws-first-report", "accept"),
        AUTHORITY,
    );
    let show = w.show_as("reviewer-1");
    assert_eq!(show["threads"][0]["status"]["needs_me"], false);
    assert_ne!(show["threads"][0]["status"]["state"], "your_assessment");
    assert_eq!(show["waiting"][0]["task"], id);
    assert!(show["waiting"][0]["session"].is_null());
    assert!(show["goals"][0]["pulse"]["turns"][0]["who"].is_null());
    assert_eq!(show["goals"][0]["pulse"]["turns"][0]["next"], "hold");
    let revoked = blocked();
    assert_eq!(revoked[0]["task"], id);
    assert!(revoked[0]["who"].is_null(), "{revoked}");
    assert_eq!(
        revoked[0]["reason"],
        show["goals"][0]["pulse"]["turns"][0]["step"]
    );
    grant(&w, "reviewer-1-again", "reviewer-1", &id, json!(["assess"]));
    assert_eq!(inbox_tasks(&w, "reviewer-1"), std::slice::from_ref(&id));
    assert_eq!(w.show()["waiting"][0]["session"], "reviewer-1");
    assert_eq!(blocked(), json!([]));
    assert_eq!(
        w.show_as("reviewer-1")["threads"][0]["status"]["state"],
        "your_assessment"
    );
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
    assert_eq!(inbox_tasks(&w, "reviewer-1"), std::slice::from_ref(&id));
    let stale = assess(&w, &id, "ws-second-report", "reject");
    w.apply("correct","commander",json!({"operation":"revise","task":id,"expected":basis(&w,&id),"title":"found","requirements":"The delivered result is correct.","consumer":"reviewer-2","reason":"The reviewer is reassigned."}));
    assert_eq!(
        inbox_tasks(&w, "reviewer-1"),
        none,
        "a corrected designation moves it away"
    );
    refuse(
        &w,
        "stale",
        "reviewer-1",
        stale,
        "Expected task revision and generation must match",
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
    assert_eq!(inbox_tasks(&w, "reviewer-2"), std::slice::from_ref(&id));
    assert_eq!(inbox_tasks(&w, "reviewer-1"), none);
    refuse(
        &w,
        "former",
        "reviewer-1",
        assess(&w, &id, "ws-third-report", "accept"),
        CONSUMER,
    );
    w.apply(
        "accept",
        "reviewer-2",
        assess(&w, &id, "ws-third-report", "accept"),
    );
    assert_eq!(inbox_tasks(&w, "reviewer-2"), none);
}
