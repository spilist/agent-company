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
    assert!(check["next"].as_str().unwrap().contains("picked it up"));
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
fn a_member_take_retires_the_premortem_for_wakes_but_keeps_open_work_deliverable() {
    let mut w = Workspace::new();
    let main = start(&w);
    let mission = create_mission(&w, &main);
    let db = Connection::open(w.store.join("journal.sqlite3")).unwrap();
    registered(&db);
    let tasks = ["unclaimed", "claimed", "opened"].map(|key| {
        let made = w.apply(key, "worker-a", work(&w, &main, &mission));
        let task = made["result"]["object"].as_str().unwrap();
        age_revision(&db, task);
        task.to_owned()
    });
    sample(&mut w, 1);
    let sampled = sample(&mut w, 2);
    let source = &w.show()["comments"][0]["source"];
    w.apply("vacate", "commander", json!({"operation":"revoke_commission","commission":"commission","reason":"Leave main vacant"}));
    for (key, session, capabilities) in [
        ("member", "worker-a", json!(["work"])),
        ("officer", "worker-b", json!(["stand_in", "create"])),
    ] {
        w.apply(
            key,
            "commander",
            json!({"operation":"grant","session":session,"scope":{"kind":"company"},
            "capabilities":capabilities,"source":source,"reason":"Cover the vacancy"}),
        );
    }
    w.apply("unlock", "commander", json!({"operation":"seat_loop","enabled":false,"skip":[],"expected":0,
        "stand_in_quiet_minutes":0,"stand_in_unlock":"officer","reason":"Follow up on current notices"}));
    let view = w.show();
    let officer = &view["main_brief"]["officer"];
    let [unclaimed, claimed, opened] = tasks.each_ref().map(|task| {
        let check = sampled["checks"]
            .as_object()
            .unwrap()
            .values()
            .find(|row| row["task"] == *task)
            .unwrap();
        found(
            officer,
            "left",
            "comment",
            check["notice"].as_str().unwrap(),
        )
    });
    let wake = |row: &Value| json!({"operation":"wake","thread":row["thread"],"comment":row["comment"],"digest":row["digest"]});
    let follow_up = |row: &Value, key: &str| {
        let mut command = work(&w, row["thread"].as_str().unwrap(), &mission);
        command["in_reply_to"] = row["comment"].clone();
        command["wake_key"] = json!(key);
        command
    };
    let deliver = |row: &Value, key: &str| {
        json!({"operation":"comment","thread":row["thread"],
        "in_reply_to":row["comment"],"reply_digest":row["digest"],"wake_key":key,
        "outcome":"handed_over","body":"The member picked up the task."})
    };
    w.apply("wake-claim", "worker-b", wake(claimed));
    w.apply("wake-open", "worker-b", wake(opened));
    w.apply("follow-up", "worker-b", follow_up(opened, "wake-open"));
    for (i, task) in tasks.iter().enumerate() {
        w.apply(
            &format!("take-{i}"),
            "worker-a",
            json!({"operation":"take","task":task,"expected":w.basis_for(task)}),
        );
    }
    w.reject("late-wake", "worker-b", wake(unclaimed));
    w.reject("late-task", "worker-b", follow_up(claimed, "wake-claim"));
    w.reject("late-reply", "worker-b", deliver(claimed, "wake-claim"));
    let sent = w.apply("deliver", "worker-b", deliver(opened, "wake-open"));
    assert_eq!(sent["result"]["origin"], "routine");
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

#[test]
fn a_goal_check_covers_only_the_work_and_hold_it_sampled_and_only_for_the_commander() {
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
    assert_eq!(replaced["items"][0]["task"], task);
    assert_eq!(replaced["items"][0]["changed"], true);
    assert_eq!(
        (
            replaced["state"].as_str(),
            replaced["changed_open"].as_u64()
        ),
        (Some("changed"), Some(1))
    );
    assert!(replaced["at"].is_string());
    w.apply("ask","worker-a",json!({"operation":"question","thread":next,"basis":thread(&w,&next)["basis"],"body":"Which way?","options":[],"respondent":"commander","affects":[{"kind":"task","id":next}],"supersedes":null}));
    let hold =
        |reason: &str| json!({"operation":"hold","thread":next,"seconds":600,"reason":reason});
    w.apply("hold-a", "worker-a", hold("Wait for the first gate"));
    sample(&mut w, 4);
    let fresh = goal_check(&w, &mission);
    assert_eq!(fresh["state"], "unconfirmed");
    assert_eq!(fresh["unconfirmed"], 1);
    assert!(fresh["changed_open"].is_null());
    sample(&mut w, 5);
    let covered = goal_check(&w, &mission);
    assert_eq!(covered["state"], "paused");
    assert!(covered["changed_open"].is_null());
    assert_eq!(covered["items"][0]["task"], next);
    w.apply("hold-b", "worker-a", hold("Wait for the second gate"));
    let after = goal_check(&w, &mission);
    assert_eq!(after["state"], "changed");
    assert_eq!(after["changed_open"], 1);
    assert_eq!(
        after["items"][0]["hold"]["reason"],
        "Wait for the first gate"
    );
    let shows_check = |view: &Value| {
        let any = |list: &Value, key: &str| {
            let rows = list.as_array().unwrap().iter();
            rows.filter(|row| row[key].is_object()).count() > 0
        };
        (
            any(&view["home"]["goals"], "check"),
            any(&view["schedules"], "premortem"),
        )
    };
    assert_eq!(shows_check(&w.show_as("worker-a")), (false, false));
    assert_eq!(shows_check(&w.show()), (true, true));
}
