//! The three-hour check of ready work no one has taken: one notice, paused by a question or a
//! thread hold as the pool is, and told apart from work an earlier start holds.
use super::*;

// The task was ready long before the first (late) observation.
fn age_revision(db: &Connection, task: &str) {
    assert_eq!(
        db.execute(
            "UPDATE tasks SET document=json_set(document,'$.revisions[#-1].recorded_at',
         strftime('%Y-%m-%dT%H:%M:%fZ','now','-4 hours')) WHERE id=?1",
            [task],
        )
        .unwrap(),
        1
    );
}

#[test]
fn premortem_checks_unclaimed_work_once_and_retires_it_on_take() {
    let (mut w, db, _, task) = unclaimed();
    age_revision(&db, &task);
    assert_eq!(sample(&mut w, 1)["checks"], json!({}));
    let before = main_pending(&w);
    let second = sample(&mut w, 2);
    let checks = second["checks"].as_object().unwrap();
    let (key, check) = checks.iter().next().expect("unclaimed work");
    assert!(check["next"].as_str().unwrap().contains("pickup"));
    assert_eq!(main_pending(&w), before + 1);
    // A thread hold keeps the work out of the pool, so its pickup check pauses until release.
    let hold = |seconds| json!({"operation":"hold","thread":task,"seconds":seconds,"reason":"Wait for the gate"});
    w.apply("hold-ready", "worker-a", hold(60));
    assert_eq!(main_pending(&w), before);
    let held = sample(&mut w, 3);
    assert_eq!(held["checks"][key]["pause"]["hold"], "Wait for the gate");
    assert_eq!(held["checks"][key]["notice"], check["notice"]);
    w.apply("release-ready", "worker-a", hold(0));
    assert_eq!(main_pending(&w), before + 1);
    w.apply("ask-peer", "worker-a", question(&w, &task, "worker-b"));
    let paused = sample(&mut w, 4);
    assert_eq!(paused["checks"][key]["pause"]["respondent"], "worker-b");
    assert_eq!(paused["checks"][key]["notice"], check["notice"]);
    assert_eq!(main_pending(&w), before);
    w.apply("reply-peer","worker-b",json!({"operation":"answer","thread":task,"question":"ask-peer","basis":thread(&w,&task)["basis"],"body":"Installation"}));
    assert_eq!(main_pending(&w), before + 1);
    w.apply("change","worker-a",json!({"operation":"revise","task":task,"expected":w.basis_for(&task),"title":"Revised","requirements":"Observe the real request.","consumer":"worker-b","reason":"New scope"}));
    assert_eq!(main_pending(&w), before);
    age_revision(&db, &task);
    assert_eq!(sample(&mut w, 5)["checks"], json!({}));
    super::super::super::idle_offer_test::register_peer(&w, "prior-worker", &task);
    let changed = sample(&mut w, 6);
    let checks = changed["checks"].as_object().unwrap();
    let next = &checks.values().next().unwrap()["next"];
    assert!(next.as_str().unwrap().contains("prior-worker"));
    assert_eq!(next, &w.show()["idle_offer"]["held"][0]["resume_when"]);
    assert!(changed["checks"][key].is_null());
    assert_eq!(main_pending(&w), before + 1);
    // The notice tells a held pickup from unclaimed work.
    let show = w.show();
    let notice = show["comments"]
        .as_array()
        .unwrap()
        .iter()
        .rfind(|c| c["id"].as_str().unwrap().starts_with("premortem-"))
        .unwrap();
    let body = notice["body"].as_str().unwrap();
    assert!(
        body.contains("is ready but held by an earlier start (peer_held"),
        "{body}"
    );
    w.apply(
        "begin",
        "worker-a",
        json!({"operation":"take","task":task,"expected":w.basis_for(&task)}),
    );
    assert_eq!(main_pending(&w), before);
}

#[test]
fn premortem_pickup_restarts_at_each_rejection_and_revision() {
    let (mut w, db, _, task) = unclaimed();
    age_revision(&db, &task);
    for generation in 1..=2 {
        let take = format!("take-{generation}");
        let report = format!("report-{generation}");
        w.apply(
            &take,
            "worker-a",
            json!({"operation":"take","task":task,"expected":w.basis_for(&task)}),
        );
        w.apply(&report,"worker-a",json!({"operation":"report","task":task,"expected":w.basis_for(&task),"sortie":format!("ws-{take}"),"summary":"Delivered.","evidence":[{"reference":"test","observation":"Observed."}]}));
        w.apply(
            &format!("judge-{generation}"),
            "worker-b",
            binding((2 * generation - 1) as u64, "worker-b"),
        );
        w.apply(&format!("reject-{generation}"),"worker-b",json!({"operation":"assess","task":task,"expected":w.basis_for(&task),"report":format!("ws-{report}"),"verdict":"reject","summary":"Needs repair.","evidence":[{"reference":"test","observation":"Rejected."}]}));
        w.apply(
            &format!("resume-{generation}"),
            "worker-a",
            binding((2 * generation) as u64, "worker-a"),
        );
        let first = 2 * generation - 1;
        assert_eq!(sample(&mut w, first)["checks"], json!({}));
        let next = sample(&mut w, first + 1);
        let check = next["checks"].as_object().unwrap().values().next().unwrap();
        assert_eq!(
            check["since"],
            w.show()["journal"]["tasks"][0]["assessments"][generation as usize - 1]["recorded_at"]
        );
        assert_eq!(check["state"], "watching");
        assert!(check["notice"].is_null());
    }
    w.apply("change","worker-a",json!({"operation":"revise","task":task,"expected":w.basis_for(&task),"title":"Revised","requirements":"Observe the real request.","consumer":"worker-b","reason":"New scope"}));
    assert_eq!(sample(&mut w, 5)["checks"], json!({}));
    let next = sample(&mut w, 6);
    let check = next["checks"].as_object().unwrap().values().next().unwrap();
    assert_eq!(
        check["since"],
        w.show()["journal"]["tasks"][0]["revisions"][1]["recorded_at"]
    );
    assert_eq!(check["state"], "watching");
}

fn goal_check(w: &Workspace, mission: &str) -> Value {
    w.show()["home"]["goals"]
        .as_array()
        .unwrap()
        .iter()
        .find(|g| g["mission"] == mission)
        .unwrap()["check"]
        .clone()
}

#[test]
fn a_sample_cannot_clear_later_work_or_cover_an_equal_size_replacement() {
    let mut w = Workspace::new();
    let main = start(&w);
    let mission = w.apply("goal", "worker-a", interpret(&w, &main))["result"]["object"]
        .as_str()
        .unwrap()
        .to_owned();
    sample(&mut w, 1);
    assert_eq!(goal_check(&w, &mission)["state"], "clear");
    let task = w.apply("first-task", "worker-a", work(&w, &main, &mission))["result"]["object"]
        .as_str()
        .unwrap()
        .to_owned();
    let changed = goal_check(&w, &mission);
    assert_eq!(
        (changed["state"].as_str(), changed["changed_open"].as_u64()),
        (Some("changed"), Some(1))
    );
    assert!(changed["at"].is_string());
    sample(&mut w, 2);
    sample(&mut w, 3);
    let watching = goal_check(&w, &mission);
    assert_eq!(watching["state"], "watching");
    w.apply("later-note", "commander", json!({"operation":"comment","thread":task,"body":"Checked the supply queue. Wait for the route."}));
    let live = goal_check(&w, &mission);
    assert_eq!(live["state"], watching["state"]);
    assert_eq!(live["at"], watching["at"]);
    assert_eq!(live["items"][0]["comment"]["by"], "commander");
    assert_eq!(live["items"][0]["comment"]["thread"], task);
    w.apply(
        "take-first",
        "worker-a",
        json!({"operation":"take","task":task,"expected":w.basis_for(&task)}),
    );
    assert_eq!(goal_check(&w, &mission)["state"], "changed");
    w.apply("cancel-first", "commander", json!({"operation":"cancel","task":task,"expected":w.basis_for(&task),"reason":"Replace the task"}));
    let next = w.apply("replacement", "worker-a", work(&w, &main, &mission))["result"]["object"]
        .as_str()
        .unwrap()
        .to_owned();
    let replaced = goal_check(&w, &mission);
    assert_eq!(
        (
            replaced["state"].as_str(),
            replaced["changed_open"].as_u64()
        ),
        (Some("changed"), Some(1))
    );
    assert!(replaced["at"].is_string());
    sample(&mut w, 4);
    let fresh = goal_check(&w, &mission);
    assert_eq!(fresh["state"], "unconfirmed");
    assert_eq!(fresh["unconfirmed"], 1);
    sample(&mut w, 5);
    let covered = goal_check(&w, &mission);
    assert_eq!(covered["state"], "watching");
    assert_eq!(covered["items"][0]["task"], next);
}

#[test]
fn a_same_identity_hold_reason_change_is_changed_and_worker_view_reads_consistently() {
    let mut w = Workspace::new();
    let main = start(&w);
    let mission = w.apply("goal", "worker-a", interpret(&w, &main))["result"]["object"]
        .as_str()
        .unwrap()
        .to_owned();
    let task = w.apply("held-task", "worker-a", work(&w, &main, &mission))["result"]["object"]
        .as_str()
        .unwrap()
        .to_owned();
    let hold =
        |reason: &str| json!({"operation":"hold","thread":task,"seconds":600,"reason":reason});
    w.apply("hold-a", "worker-a", hold("Wait for the first gate"));
    sample(&mut w, 1);
    sample(&mut w, 2);
    let before = goal_check(&w, &mission);
    assert_eq!(before["state"], "paused");
    assert_eq!(
        before["items"][0]["hold"]["reason"],
        "Wait for the first gate"
    );
    w.apply("hold-b", "worker-a", hold("Wait for the second gate"));
    let after = goal_check(&w, &mission);
    assert_eq!(after["state"], "changed");
    assert_eq!(after["changed_open"], 1);
    assert_eq!(
        after["items"][0]["hold"]["reason"],
        "Wait for the first gate"
    );
    let worker = w.show_as("worker-a");
    assert!(
        worker["home"]["goals"]
            .as_array()
            .unwrap()
            .iter()
            .any(|g| g["mission"] == mission && g["check"].is_object())
    );
    assert!(
        worker["schedules"]
            .as_array()
            .unwrap()
            .iter()
            .any(|s| s["premortem"].is_object())
    );
}

#[test]
fn first_observation_and_a_commanders_question_do_not_read_as_changed() {
    let mut w = Workspace::new();
    let main = start(&w);
    let mission = w.apply("goal", "worker-a", interpret(&w, &main))["result"]["object"]
        .as_str()
        .unwrap()
        .to_owned();
    let task = w.apply("asked-task", "worker-a", work(&w, &main, &mission))["result"]["object"]
        .as_str()
        .unwrap()
        .to_owned();
    w.apply(
        "ask",
        "worker-a",
        json!({"operation":"question","thread":task,"basis":thread(&w,&task)["basis"],"body":"Which way?","options":[],"respondent":"commander","affects":[{"kind":"task","id":task}],"supersedes":null}),
    );
    w.apply(
        "hold",
        "worker-a",
        json!({"operation":"hold","thread":task,"seconds":600,"reason":"Wait for answer"}),
    );
    sample(&mut w, 1);
    let first = goal_check(&w, &mission);
    assert_eq!(first["state"], "unconfirmed");
    assert!(first["changed_open"].is_null());
    assert_eq!(first["unconfirmed"], 1);
    sample(&mut w, 2);
    let second = goal_check(&w, &mission);
    assert_eq!(second["state"], "paused");
    assert!(second["changed_open"].is_null());
    assert_eq!(second["items"][0]["hold"]["reason"], "Wait for answer");
}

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

    // The queue saved another head: only the evidence the advice names moved.
    saved('c', None);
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
