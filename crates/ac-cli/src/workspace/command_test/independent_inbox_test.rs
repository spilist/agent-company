use super::independent_result_test::{assess, basis, grant, open, report, session, take};
use super::*;
use std::process::Command;

/// The Work flow line for the task titled `title`, wherever the first screen files it.
fn flow_line(w: &Workspace, title: &str) -> String {
    let flow = &w.show()["home"]["flow"];
    let lines: Vec<_> = ["alerts", "tasks"]
        .iter()
        .flat_map(|k| flow[k].as_array().unwrap().iter())
        .filter_map(Value::as_str)
        .filter(|l| l.contains(&format!(" · {title} · ")))
        .collect();
    assert_eq!(lines.len(), 1, "one flow line for {title}: {flow}");
    lines[0].to_owned()
}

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
    let actionable = " · found · reviewer-1 · ";
    assert!(flow_line(&w, "found").contains(actionable));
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
    let show = w.show_as("reviewer-1");
    assert_eq!(show["threads"][0]["status"]["needs_me"], false);
    assert_ne!(show["threads"][0]["status"]["state"], "your_assessment");
    assert_eq!(show["waiting"][0]["task"], id);
    assert!(show["waiting"][0]["session"].is_null());
    assert!(show["goals"][0]["pulse"]["turns"][0]["who"].is_null());
    assert_eq!(show["goals"][0]["pulse"]["turns"][0]["next"], "hold");
    let revoked = flow_line(&w, "found");
    assert!(
        revoked
            .contains(" · found · no eligible reviewer · reviewer-1 designated, cannot assess · "),
        "Work flow agrees with the unassigned wait row: {revoked}"
    );
    assert!(!revoked.contains(actionable));
    grant(&w, "reviewer-1-again", "reviewer-1", &id, json!(["assess"]));
    assert_eq!(inbox_tasks(&w, "reviewer-1"), std::slice::from_ref(&id));
    assert_eq!(w.show()["waiting"][0]["session"], "reviewer-1");
    let restored = flow_line(&w, "found");
    assert!(restored.contains(actionable), "{restored}");
    assert!(!restored.contains("cannot assess"));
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
    assert_eq!(inbox_tasks(&w, "reviewer-2"), std::slice::from_ref(&id));
    assert_eq!(inbox_tasks(&w, "reviewer-1"), none);
    w.apply(
        "accept",
        "reviewer-2",
        assess(&w, &id, "ws-third-report", "accept"),
    );
    assert_eq!(inbox_tasks(&w, "reviewer-2"), none);
}
