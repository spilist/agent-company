use super::pickup::goal_check;
use super::*;
use rusqlite::params;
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
    db.execute(
        "UPDATE workspace_schedule_runs SET result=json_remove(result,?1,?2) WHERE device='goal-premortem' AND due_at=10800",
        params![
            format!("$.goals.{mission}.open.{id}.reviewer"),
            format!("$.goals.{mission}.open.{id}.landing")
        ],
    )
    .unwrap();
    let stored: Value = serde_json::from_str(
        &db.query_row(
            "SELECT result FROM workspace_schedule_runs WHERE device='goal-premortem' AND due_at=10800",
            [],
            |r| r.get::<_, String>(0),
        )
        .unwrap(),
    )
    .unwrap();
    let entry = stored["goals"][&mission]["open"][&id].as_object().unwrap();
    assert!(entry.contains_key("phase") && !entry.contains_key("reviewer"));
    assert!(goal_check(&w, &mission)["changed_open"].is_null());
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
#[test]
fn a_failed_sample_is_recorded_and_marks_the_goal_uncertain_until_the_next_sample() {
    let mut w = Workspace::new();
    let main = start(&w);
    let mission = w.apply("goal", "worker-a", interpret(&w, &main))["result"]["object"]
        .as_str()
        .unwrap()
        .to_owned();
    let task = w.apply("work-task", "worker-a", work(&w, &main, &mission))["result"]["object"]
        .as_str()
        .unwrap()
        .to_owned();
    let db = Connection::open(w.store.join("journal.sqlite3")).unwrap();
    until("premortem registration", || {
        db.prepare("SELECT 1 FROM workspace_schedules WHERE device='goal-premortem'")
            .unwrap()
            .exists([])
            .unwrap()
            .then_some(())
    });
    sample(&mut w, 1);
    let before = goal_check(&w, &mission);
    assert_ne!(before["state"], "uncertain");
    assert!(before["at"].is_string());
    w.stop();
    db.execute(
        "DELETE FROM workspace_threads WHERE id='main-operations-thread'",
        [],
    )
    .unwrap();
    db.execute(
        "INSERT INTO workspace_schedules(device,interval_seconds,next_due_at) VALUES ('retro-isolated',60,unixepoch('now')-100)",
        [],
    )
    .unwrap();
    db.execute(
        "UPDATE tasks SET document=json_set(document,'$.state.phase','reported','$.latest_report',json('null')) WHERE id=?1",
        [&task],
    )
    .unwrap();
    db.execute(
        "UPDATE workspace_schedules SET next_due_at=?1 WHERE device='goal-premortem'",
        [2 * 10800],
    )
    .unwrap();
    w.start();
    until("failed sample run", || {
        db.prepare("SELECT 1 FROM workspace_schedule_runs WHERE device='goal-premortem' AND due_at=?1 AND finished_at IS NOT NULL")
            .unwrap()
            .exists([2 * 10800])
            .unwrap()
            .then_some(())
    });
    until("isolated due device", || {
        db.prepare("SELECT 1 FROM workspace_schedule_runs WHERE device='retro-isolated' AND finished_at IS NOT NULL")
            .unwrap()
            .exists([])
            .unwrap()
            .then_some(())
    });
    let (result, finished, last_result, open, advance): (String, i64, String, i64, i64) = db
        .query_row(
            "SELECT r.result, r.finished_at, s.last_result, (SELECT count(*) FROM workspace_schedule_runs WHERE device='goal-premortem' AND finished_at IS NULL), s.next_due_at FROM workspace_schedule_runs r JOIN workspace_schedules s ON s.device=r.device WHERE r.device='goal-premortem' AND r.due_at=?1",
            [2 * 10800],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
        )
        .unwrap();
    assert!(result.contains("\"failed\""), "{result}");
    assert!(finished > 0);
    assert_eq!(advance, finished + 10800);
    assert!(
        last_result.contains("Premortem sample failed"),
        "{last_result}"
    );
    assert_eq!(open, 0);
    assert!(
        !db.prepare("SELECT 1 FROM workspace_threads WHERE id='main-operations-thread'")
            .unwrap()
            .exists([])
            .unwrap(),
        "partial sample write must roll back"
    );
    let isolated: String = db
        .query_row(
            "SELECT result FROM workspace_schedule_runs WHERE device='retro-isolated'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(isolated, "ok");
    let failed = goal_check(&w, &mission);
    assert_eq!(failed["state"], "uncertain");
    assert!(failed["at"].is_null(), "{failed}");
    assert_eq!(failed["items"], json!([]));
    let first = w.show_in_view("commander", "first")["home"]["goals"]
        .as_array()
        .unwrap()
        .iter()
        .find(|g| g["mission"] == mission)
        .unwrap()["check"]
        .clone();
    assert_eq!(first["state"], "uncertain");
    assert!(first["at"].is_null());
    let schedule = w.show()["schedules"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["device"] == "goal-premortem")
        .unwrap()
        .clone();
    assert_eq!(schedule["status"], "uncertain");
    assert!(schedule["premortem"].is_null());
    assert!(
        schedule["last_result"]
            .as_str()
            .unwrap()
            .contains("Premortem sample failed")
    );
    db.execute_batch("DELETE FROM workspace_schedule_runs WHERE device='retro-isolated'; DELETE FROM workspace_schedules WHERE device='retro-isolated';").unwrap();
    w.stop();
    db.execute(
        "UPDATE tasks SET document=json_set(document,'$.state.phase','ready') WHERE id=?1",
        [&task],
    )
    .unwrap();
    db.execute(
        "UPDATE workspace_schedules SET next_due_at=?1 WHERE device='goal-premortem'",
        [3 * 10800],
    )
    .unwrap();
    w.start();
    until("next successful sample", || {
        db.prepare("SELECT 1 FROM workspace_schedule_runs WHERE device='goal-premortem' AND due_at=?1 AND finished_at IS NOT NULL")
            .unwrap()
            .exists([3 * 10800])
            .unwrap()
            .then_some(())
    });
    let recovered = goal_check(&w, &mission);
    assert_ne!(recovered["state"], "uncertain", "{recovered}");
    assert!(recovered["at"].is_string());
    assert!(
        db.prepare("SELECT 1 FROM workspace_threads WHERE id='main-operations-thread'")
            .unwrap()
            .exists([])
            .unwrap()
    );
}
#[test]
fn a_started_sample_survives_a_finish_failure_as_uncertain_without_refire() {
    let mut w = Workspace::new();
    let main = start(&w);
    let mission = w.apply("goal", "worker-a", interpret(&w, &main))["result"]["object"]
        .as_str()
        .unwrap()
        .to_owned();
    let db = Connection::open(w.store.join("journal.sqlite3")).unwrap();
    until("premortem registration", || {
        db.prepare("SELECT 1 FROM workspace_schedules WHERE device='goal-premortem'")
            .unwrap()
            .exists([])
            .unwrap()
            .then_some(())
    });
    sample(&mut w, 1);
    assert_eq!(goal_check(&w, &mission)["state"], "clear");
    w.stop();
    db.execute_batch(
        "CREATE TRIGGER fail_finish BEFORE UPDATE OF finished_at ON workspace_schedule_runs BEGIN SELECT RAISE(ABORT,'finish failed'); END;",
    )
    .unwrap();
    db.execute(
        "UPDATE workspace_schedules SET next_due_at=?1 WHERE device='goal-premortem'",
        [2 * 10800],
    )
    .unwrap();
    w.start();
    until("dangling started run", || {
        db.prepare("SELECT 1 FROM workspace_schedule_runs WHERE device='goal-premortem' AND due_at=?1 AND finished_at IS NULL")
            .unwrap()
            .exists([2 * 10800])
            .unwrap()
            .then_some(())
    });
    let check = goal_check(&w, &mission);
    assert_eq!(check["state"], "uncertain");
    assert!(check["at"].is_null());
    let schedule = w.show()["schedules"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["device"] == "goal-premortem")
        .unwrap()
        .clone();
    assert_eq!(schedule["status"], "uncertain");
    assert!(schedule["premortem"].is_null());
    w.stop();
    w.start();
    std::thread::sleep(std::time::Duration::from_millis(500));
    let (runs, open): (i64, i64) = db
        .query_row(
            "SELECT count(*), (SELECT count(*) FROM workspace_schedule_runs WHERE device='goal-premortem' AND finished_at IS NULL) FROM workspace_schedule_runs WHERE device='goal-premortem'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!(runs, 2);
    assert_eq!(open, 1);
    assert_eq!(goal_check(&w, &mission)["state"], "uncertain");
}

pub(super) fn connected_status(w: &Workspace, thread: &str, read: &str) -> Value {
    let key = std::fs::read_to_string(w.credential("commander")).unwrap();
    let answer: Value = ureq::get(format!("{}/api/state?status={thread}{read}", w.endpoint))
        .header("authorization", format!("Bearer {}", key.trim()))
        .header("ac-view", "look")
        .call()
        .unwrap()
        .body_mut()
        .read_json()
        .unwrap();
    answer["status"].clone()
}

pub(super) fn connected_read_matches_full_status(w: &Workspace) {
    let show = w.show();
    let main = show["main_conversation"].as_str().unwrap();
    let narrow = connected_status(w, main, "&read=summary");
    assert_eq!(narrow["thread"], connected_status(w, main, "")["thread"]);
}
