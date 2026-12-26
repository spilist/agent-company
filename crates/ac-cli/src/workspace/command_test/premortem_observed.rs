use super::pickup::goal_check;
use super::*;
use rusqlite::params;
#[test]
fn a_landing_change_or_a_revoked_judge_marks_the_sampled_advice_historical() {
    let mut w = Workspace::new();
    let main = start(&w);
    let mission = create_mission(&w, &main);
    let task = w.apply("work", "worker-a", work(&w, &main, &mission))["result"]["object"]
        .as_str()
        .unwrap()
        .to_owned();
    let grant = |w: &Workspace, key: &str| {
        w.apply(key,"commander",json!({"operation":"grant","session":"worker-b","scope":{"kind":"target","key":format!("task:{task}")},"capabilities":["assess"],"source":w.show()["comments"][0]["source"],"reason":"The named consumer judges this task."}));
    };
    grant(&w, "judge");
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
    let row = |check: &Value, id: &str| found(check, "items", "task", id).clone();
    let next = row(&covered, &task)["next"].as_str().unwrap().to_owned();
    assert!(next.contains("saved head aaaaaaaa"), "{next}");
    let changed_task = |w: &Workspace, reason: &str| {
        let check = goal_check(w, &mission);
        assert_eq!(check["state"], "changed", "{reason}");
        assert_eq!(check["changed_open"], 1, "{reason}");
        assert_eq!(row(&check, &task)["changed"], true, "{reason}");
        assert!(row(&check, &neighbour)["changed"].is_null(), "{reason}");
        check
    };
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
    let store = |result: &str| {
        db.execute(
            "UPDATE workspace_schedule_runs SET result=?1 WHERE device='goal-premortem' AND due_at=?2",
            params![result, 2 * 10800],
        )
        .unwrap()
    };
    store(&older.to_string());
    assert!(goal_check(&w, &mission)["changed_open"].is_null());
    let revoke = |w: &Workspace, key: &str, grant: &str| {
        w.apply(
            key,
            "commander",
            json!({"operation":"revoke","grant":grant,"reason":"Designation cancelled."}),
        );
    };
    revoke(&w, "revoke", "judge");
    changed_task(&w, "an older sample after its judge was revoked");
    grant(&w, "judge-again");
    assert!(goal_check(&w, &mission)["changed_open"].is_null());
    saved('c', None);
    changed_task(&w, "an older sample after its saved head moved");
    store(&current);
    let moved = changed_task(&w, "the saved head moved");
    assert_eq!(moved["at"], covered["at"]);
    assert_eq!(row(&moved, &task)["next"], next.as_str());
    let first = w.show_in_view("commander", "first");
    let first = &found(&first["home"], "goals", "mission", &mission)["check"];
    assert_eq!(first["state"], "changed");
    assert_eq!(row(first, &task)["changed"], true);
    saved('c', Some("conflict with main"));
    sample(&mut w, 3);
    assert!(goal_check(&w, &mission)["changed_open"].is_null());
    saved('c', Some("verification failed"));
    changed_task(&w, "the queue is blocked for another reason");
    revoke(&w, "revoke-again", "judge-again");
    saved('c', None);
    sample(&mut w, 4);
    let resampled = goal_check(&w, &mission);
    assert!(resampled["changed_open"].is_null(), "{resampled}");
    let next = row(&resampled, &task)["next"].clone();
    assert!(next.as_str().unwrap().contains("saved head cccccccc"));
    grant(&w, "judge-third");
    changed_task(&w, "a judge was designated");
}
#[test]
fn a_failed_or_unfinished_sample_leaves_the_goal_uncertain_until_a_sample_completes() {
    let mut w = Workspace::new();
    let main = start(&w);
    let (mission, task) = create_work(&w, &main);
    let db = Connection::open(w.store.join("journal.sqlite3")).unwrap();
    registered(&db);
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
    let (finished, advance): (i64, i64) = db
        .query_row(
            "SELECT r.finished_at, s.next_due_at FROM workspace_schedule_runs r JOIN workspace_schedules s ON s.device=r.device WHERE r.device='goal-premortem' AND r.due_at=?1",
            [2 * 10800],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!(advance, finished + 10800);
    assert!(
        !db.prepare("SELECT 1 FROM workspace_threads WHERE id='main-operations-thread'")
            .unwrap()
            .exists([])
            .unwrap(),
        "partial sample write must roll back"
    );
    let failed = goal_check(&w, &mission);
    assert_eq!(failed["state"], "uncertain");
    assert!(failed["at"].is_null(), "{failed}");
    assert_eq!(failed["items"], json!([]));
    let schedule =
        |w: &Workspace| found(&w.show(), "schedules", "device", "goal-premortem").clone();
    let shown = schedule(&w);
    assert_eq!(shown["status"], "uncertain");
    assert!(shown["premortem"].is_null());
    let said = shown["last_result"].as_str().unwrap();
    assert!(said.contains("Premortem sample failed"), "{said}");
    db.execute_batch("DELETE FROM workspace_schedule_runs WHERE device='retro-isolated'; DELETE FROM workspace_schedules WHERE device='retro-isolated';").unwrap();
    db.execute(
        "UPDATE tasks SET document=json_set(document,'$.state.phase','ready') WHERE id=?1",
        [&task],
    )
    .unwrap();
    sample(&mut w, 3);
    let recovered = goal_check(&w, &mission);
    assert_ne!(recovered["state"], "uncertain", "{recovered}");
    assert!(recovered["at"].is_string());
    assert!(
        db.prepare("SELECT 1 FROM workspace_threads WHERE id='main-operations-thread'")
            .unwrap()
            .exists([])
            .unwrap()
    );
    w.stop();
    db.execute_batch(
        "CREATE TRIGGER fail_finish BEFORE UPDATE OF finished_at ON workspace_schedule_runs BEGIN SELECT RAISE(ABORT,'finish failed'); END;",
    )
    .unwrap();
    db.execute(
        "UPDATE workspace_schedules SET next_due_at=?1 WHERE device='goal-premortem'",
        [4 * 10800],
    )
    .unwrap();
    w.start();
    until("dangling started run", || {
        db.prepare("SELECT 1 FROM workspace_schedule_runs WHERE device='goal-premortem' AND due_at=?1 AND finished_at IS NULL")
            .unwrap()
            .exists([4 * 10800])
            .unwrap()
            .then_some(())
    });
    let dangling = goal_check(&w, &mission);
    assert_eq!(dangling["state"], "uncertain");
    assert!(dangling["at"].is_null());
    assert_eq!(schedule(&w)["status"], "uncertain");
    assert!(schedule(&w)["premortem"].is_null());
    w.stop();
    w.start();
    std::thread::sleep(std::time::Duration::from_millis(500));
    let runs: (i64, i64) = db
        .query_row(
            "SELECT count(*), count(*) FILTER (WHERE finished_at IS NULL) FROM workspace_schedule_runs WHERE device='goal-premortem'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!(runs, (4, 1));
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
