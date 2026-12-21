//! Each sampled task's observation as the goal check compares it: a change to a fact the next
//! action depends on marks the sampled advice as past until the next sample, and nothing else does.
use super::pickup::goal_check;
use super::*;
use rusqlite::params;

/// A queue change on the same report leaves phase, revision, judge and hold as they were, yet
/// the sampled next names the old queue state: the check reads changed until the next sample.
#[test]
fn a_landing_change_on_the_same_report_marks_the_sampled_advice_historical() {
    let mut w = Workspace::new();
    let main = start(&w);
    let mission = w.apply("goal", "worker-a", interpret(&w, &main))["result"]["object"]
        .as_str()
        .unwrap()
        .to_owned();
    let mut own = work(&w, &main, &mission);
    own["consumer"] = json!("worker-a");
    let task = w.apply("work", "worker-a", own)["result"]["object"]
        .as_str()
        .unwrap()
        .to_owned();
    w.apply(
        "take-own",
        "worker-a",
        json!({"operation":"take","task":task,"expected":w.basis_for(&task)}),
    );
    w.apply("report-own","worker-a",json!({"operation":"report","task":task,"expected":w.basis_for(&task),"sortie":"ws-take-own","summary":"Delivered.","commit":"1".repeat(40),"gate":{"status":"pass","observation":"Verified"},"evidence":[{"reference":"ac:queue","observation":"routine"}]}));
    // A neighbour in the same goal that nothing changes keeps its sampled advice current.
    let neighbour = w.apply("neighbour", "worker-a", work(&w, &main, &mission))["result"]["object"]
        .as_str()
        .unwrap()
        .to_owned();
    let report = "ws-report-own";
    let db = Connection::open(w.store.join("journal.sqlite3")).unwrap();
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS landing_progress(task TEXT PRIMARY KEY,report TEXT,status TEXT);
         CREATE TABLE IF NOT EXISTS landing_checks(report TEXT PRIMARY KEY,snapshot TEXT NOT NULL);",
    )
    .unwrap();
    db.execute(
        "INSERT INTO landing_progress VALUES(?1,?2,'active')",
        [&task, report],
    )
    .unwrap();
    let saved = |head: char, blocked: Option<&str>| {
        let mut check = json!({"head":head.to_string().repeat(40),"base":"b".repeat(40)});
        if let Some(reason) = blocked {
            check["blocked"] = json!(reason);
        }
        db.execute(
            "INSERT OR REPLACE INTO landing_checks VALUES(?1,?2)",
            [report, &check.to_string()],
        )
        .unwrap();
    };
    saved('a', None);
    sample(&mut w, 1);
    sample(&mut w, 2);
    let covered = goal_check(&w, &mission);
    assert!(covered["changed_open"].is_null(), "{covered}");
    let row = |check: &Value, id: &str| {
        check["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|i| i["task"] == id)
            .cloned()
            .unwrap_or_else(|| panic!("no item for {id} in {check}"))
    };
    assert!(row(&covered, &neighbour)["changed"].is_null());
    let item = &row(&covered, &task);
    assert!(item["changed"].is_null());
    let next = item["next"].as_str().unwrap().to_owned();
    assert!(next.contains("saved head aaaaaaaa"), "{next}");

    // A sample from the writer before landing and reviewer were observed still covers the same
    // facts: its report row's evidence stands in for the missing key.
    let current = db
        .query_row(
            "SELECT result FROM workspace_schedule_runs WHERE device='goal-premortem' AND due_at=?1",
            [2 * 10800],
            |r| r.get::<_, String>(0),
        )
        .unwrap();
    let mut older: Value = serde_json::from_str(&current).unwrap();
    for entry in older["goals"][&mission]["open"]
        .as_object_mut()
        .unwrap()
        .values_mut()
    {
        let entry = entry.as_object_mut().unwrap();
        assert!(entry.remove("landing").is_some() && entry.remove("reviewer").is_some());
    }
    let store = |result: &Value| {
        db.execute(
            "UPDATE workspace_schedule_runs SET result=?1 WHERE device='goal-premortem' AND due_at=?2",
            params![result.to_string(), 2 * 10800],
        )
        .unwrap()
    };
    store(&older);
    assert!(goal_check(&w, &mission)["changed_open"].is_null());

    // The queue saved another head: only the evidence the advice names moved.
    saved('c', None);
    assert_eq!(goal_check(&w, &mission)["state"], "changed", "older sample");
    store(&serde_json::from_str(&current).unwrap());
    let moved = goal_check(&w, &mission);
    assert_eq!(
        (moved["state"].as_str(), moved["changed_open"].as_u64()),
        (Some("changed"), Some(1))
    );
    assert_eq!(moved["at"], covered["at"]);
    assert_eq!(row(&moved, &task)["changed"], true);
    assert_eq!(row(&moved, &task)["next"], next.as_str());
    assert!(row(&moved, &neighbour)["changed"].is_null());
    let first = w.show_in_view("commander", "first")["home"]["goals"]
        .as_array()
        .unwrap()
        .iter()
        .find(|g| g["mission"] == mission)
        .unwrap()["check"]
        .clone();
    assert_eq!(first["state"], "changed");
    assert_eq!(row(&first, &task)["changed"], true);
    sample(&mut w, 3);
    let resampled = goal_check(&w, &mission);
    assert!(resampled["changed_open"].is_null(), "{resampled}");
    assert!(row(&resampled, &task)["changed"].is_null());
    assert!(
        row(&resampled, &task)["next"]
            .as_str()
            .unwrap()
            .contains("saved head cccccccc")
    );

    // Landing parks the report: only the row's standing moves, its step stays empty.
    saved('c', Some("conflict with main"));
    let parked = goal_check(&w, &mission);
    assert_eq!(parked["state"], "changed");
    assert_eq!(row(&parked, &task)["changed"], true);
    assert!(row(&parked, &neighbour)["changed"].is_null());
    sample(&mut w, 4);
    assert!(goal_check(&w, &mission)["changed_open"].is_null());
    saved('c', Some("verification failed"));
    let reason = goal_check(&w, &mission);
    assert_eq!(reason["state"], "changed");
    assert_eq!(reason["changed_open"], 1);
    assert_eq!(row(&reason, &task)["changed"], true);
}

/// Revoking the designated reviewer's assessment authority turns the live action into a hold while
/// the named judge stays the same, so the sampled advice to assess is past advice.
#[test]
fn a_revoked_reviewer_marks_the_sampled_assessment_advice_historical() {
    let mut w = Workspace::new();
    w.apply("register-reviewer","commander",json!({"operation":"register","session":"reviewer-1","engine":"codex","provider_session":"fixture-reviewer-1","label":"reviewer-1"}));
    w.apply("judged","commander",json!({"operation":"open","title":"judged","body":"Deliver the result.","requirements":"The delivered result is correct.","session":"worker-a","consumer":"reviewer-1"}));
    let id = "ws-judged-task".to_owned();
    let source = w.show()["comments"][0]["source"].clone();
    let grant = |w: &Workspace, key: &str, who: &str, capability: &str| {
        w.apply(key,"commander",json!({"operation":"grant","session":who,"scope":{"kind":"target","key":format!("task:{id}")},"capabilities":[capability],"source":source,"reason":"Approved for this one goal."}));
    };
    grant(&w, "worker-a-work", "worker-a", "work");
    grant(&w, "reviewer-1-assess", "reviewer-1", "assess");
    w.apply(
        "take-judged",
        "worker-a",
        json!({"operation":"take","task":id,"expected":w.basis_for(&id)}),
    );
    w.apply("report-judged","worker-a",json!({"operation":"report","task":id,"expected":w.basis_for(&id),"sortie":"ws-take-judged","summary":"Delivered.","evidence":[{"reference":"fixture","observation":"Delivered."}]}));
    let db = Connection::open(w.store.join("journal.sqlite3")).unwrap();
    until("premortem registration", || {
        db.prepare("SELECT 1 FROM workspace_schedules WHERE device='goal-premortem'")
            .unwrap()
            .exists([])
            .unwrap()
            .then_some(())
    });
    let mission = w.show()["journal"]["tasks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == id)
        .unwrap()["mission"]
        .as_str()
        .unwrap()
        .to_owned();
    sample(&mut w, 1);
    let covered = goal_check(&w, &mission);
    assert!(covered["changed_open"].is_null(), "{covered}");
    assert!(covered["items"][0]["changed"].is_null());
    w.apply(
        "revoke",
        "commander",
        json!({"operation":"revoke","grant":"reviewer-1-assess","reason":"Designation cancelled."}),
    );
    let revoked = goal_check(&w, &mission);
    assert_eq!(
        (revoked["state"].as_str(), revoked["changed_open"].as_u64()),
        (Some("changed"), Some(1))
    );
    assert_eq!(revoked["items"][0]["task"], id);
    assert_eq!(revoked["items"][0]["changed"], true);
    sample(&mut w, 2);
    assert!(goal_check(&w, &mission)["changed_open"].is_null());
    grant(&w, "reviewer-1-again", "reviewer-1", "assess");
    assert_eq!(goal_check(&w, &mission)["state"], "changed");
}
