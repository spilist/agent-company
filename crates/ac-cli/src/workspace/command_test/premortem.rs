use super::super::delivery::{Overlord, pane, until};
use super::*;

fn sample(w: &mut Workspace, cycle: i64) -> Value {
    w.stop();
    let db = Connection::open(w.store.join("journal.sqlite3")).unwrap();
    db.execute(
        "UPDATE workspace_schedules SET next_due_at=?1 WHERE device='goal-premortem'",
        [cycle * 10800],
    )
    .unwrap();
    w.start();
    until("the due sample", || {
        let ready=db.prepare("SELECT 1 FROM workspace_schedule_runs WHERE device='goal-premortem' AND due_at=?1 AND finished_at IS NOT NULL").unwrap().exists([cycle*10800]).unwrap();
        ready.then(|| w.show()["schedules"][0]["premortem"].clone())
    })
}

fn unclaimed() -> (Workspace, Connection, String, String) {
    let w = Workspace::new();
    let main = start(&w);
    let (_, task) = create_work(&w, &main);
    let db = Connection::open(w.store.join("journal.sqlite3")).unwrap();
    until("premortem registration", || {
        db.prepare("SELECT 1 FROM workspace_schedules WHERE device='goal-premortem'")
            .unwrap()
            .exists([])
            .unwrap()
            .then_some(())
    });
    (w, db, main, task)
}

fn age_sample(db: &Connection, cycle: i64) {
    assert_eq!(db.execute("UPDATE workspace_schedule_runs SET result=json_set(result,'$.at',strftime('%Y-%m-%dT%H:%M:%fZ','now','-3 hours')) WHERE device='goal-premortem' AND due_at=?1", [cycle*10800]).unwrap(),1);
}

fn main_pending(w: &Workspace) -> u64 {
    let show = w.show();
    let main = show["threads"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["target"]["kind"] == "main")
        .unwrap()["id"]
        .clone();
    show["delivery"]["pending"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["thread"] == main)
        .and_then(|p| p["count"].as_u64())
        .unwrap_or(0)
}

#[test]
fn premortem_follows_report_through_install_wait_delivery_and_assessment() {
    let (mut w, task) = one_question::reported_install();
    let db = Connection::open(w.store.join("journal.sqlite3")).unwrap();
    let report = "ws-report-install";
    db.execute_batch("CREATE TABLE IF NOT EXISTS landing_progress(task TEXT PRIMARY KEY,report TEXT,status TEXT);").unwrap();
    db.execute(
        "INSERT INTO landing_progress(task,report,status) VALUES(?1,'old','done')",
        [&task],
    )
    .unwrap();
    let first = sample(&mut w, 1);
    assert_eq!(first["reports"][report]["state"], "watching");
    assert!(first["reports"][report]["landing"].is_null());
    db.execute(
        "UPDATE landing_progress SET report=?1,status='active' WHERE task=?2",
        [report, &task],
    )
    .unwrap();
    assert_eq!(w.show()["schedules"][0]["interval_seconds"], 10800);
    db.execute("UPDATE tasks SET document=json_set(document,'$.reports[0].recorded_at',strftime('%Y-%m-%dT%H:%M:%fZ','now','-3 hours')) WHERE id=?1",[&task]).unwrap();
    let mut q = question(&w, &task, "commander");
    let install = "Install 0123456789abcdef0123456789abcdef01234567";
    db.execute_batch("CREATE TABLE IF NOT EXISTS landing_checks(report TEXT PRIMARY KEY,snapshot TEXT NOT NULL);").unwrap();
    let head = "a".repeat(40);
    let saved = json!({"head":head,"base":"b".repeat(40),"ready":true,"publishing":true,"reason":"private"});
    db.execute(
        "INSERT INTO landing_checks VALUES(?1,?2)",
        [report, &saved.to_string()],
    )
    .unwrap();
    q["options"] = json!([install, "Hold"]);
    w.apply("install", "worker-a", q);
    let waiting = sample(&mut w, 2);
    assert_eq!(waiting["reports"][report]["pause"]["question"], "install");
    assert!(waiting["reports"][report]["notice"].is_null());
    w.apply("release","commander",json!({"operation":"answer","thread":task,"question":"install","basis":thread(&w,&task)["basis"],"body":install}));
    let mut own = question(&w, &task, "worker-a");
    own["options"] = json!([install, "Hold"]);
    own["grounds"] = json!("Routine decision with a linked report.");
    w.apply("own", "worker-a", own);
    w.apply("own-hold","worker-a",json!({"operation":"answer","thread":task,"question":"own","basis":thread(&w,&task)["basis"],"body":"Hold"}));
    let outstanding = sample(&mut w, 3);
    assert_eq!(
        outstanding["reports"][report]["landing"],
        json!({"status":"active","head":head,"base":"b".repeat(40),"publishing":true})
    );
    let notice = &outstanding["reports"][report]["notice"];
    assert!(notice.is_string(), "{outstanding}");
    let mut next = question(&w, &task, "commander");
    next["options"] = json!([install, "Hold"]);
    next["body"] = json!("Check this installation again?");
    w.apply("check-again", "worker-a", next);
    let paused = sample(&mut w, 4);
    assert_eq!(paused["reports"][report]["notice"], *notice);
    assert_eq!(paused["reports"][report]["state"], "paused");
    w.apply("released","commander",json!({"operation":"answer","thread":task,"question":"check-again","basis":thread(&w,&task)["basis"],"body":install}));
    db.execute(
        "UPDATE landing_progress SET status='done' WHERE task=?1",
        [&task],
    )
    .unwrap();
    let stand = Overlord::start(
        &w,
        vec![pane("%1", "codex", "fixture-worker-a", "idle", json!({}))],
    );
    w.stop();
    w.start();
    until("main sees the exact premortem delivery", || {
        let posts = stand.posts(200);
        let target = posts.iter().find(|post| {
            post["text"].as_str().is_some_and(|text| {
                text.contains("Check the current goal board")
                    && text.contains(report)
                    && text.contains("worker-b")
            })
        });
        let id = target.or_else(|| posts.last())?["id"].as_str()?;
        stand.set(vec![pane(
            "%1",
            "codex",
            "fixture-worker-a",
            "idle",
            json!({"latest_request":format!("Agent Company delivery {id}")}),
        )]);
        target?;
        w.show()["delivery"]["attempts"]
            .as_array()?
            .iter()
            .any(|a| {
                a["session"] == "worker-a"
                    && a["id"] == id
                    && a["seen_at"].is_string()
                    && a["messages"]
                        .as_array()
                        .is_some_and(|msgs| msgs.iter().any(|m| m["id"] == *notice))
            })
            .then_some(())
    });
    let again = sample(&mut w, 5);
    assert_eq!(again["reports"][report]["landing"]["status"], "done");
    assert_ne!(
        again["reports"][report]["next"],
        outstanding["reports"][report]["next"]
    );
    assert_eq!(again["reports"][report]["notice"], *notice);
    assert_eq!(again["reports"][report]["state"], "outstanding");
    w.apply("bind-judge", "worker-b", binding(1, "worker-b"));
    w.apply("assess","worker-b",json!({"operation":"assess","task":task,"expected":w.basis_for(&task),"report":report,"verdict":"accept","summary":"Checked installation.","evidence":[{"reference":"fixture","observation":"Counterexample: Lost input.\nRuled out by checking input."}]}));
    let done = sample(&mut w, 6);
    assert_eq!(
        done["departures"][report]["assessment"]["verdict"],
        "accept"
    );
    let goal = &done["goals"]["ws-goal"];
    assert_eq!(goal["previous"], 0, "{done}");
    assert_eq!(goal["accepted"], 1);
    assert_eq!(
        stand
            .posts(200)
            .iter()
            .filter(|p| p["text"].as_str().unwrap().contains("Goal premortem"))
            .count(),
        1
    );
}

#[test]
fn premortem_suppresses_delayed_delivery_on_hold_and_after_assessment() {
    let (mut w, task) = one_question::reported_install();
    let db = Connection::open(w.store.join("journal.sqlite3")).unwrap();
    db.execute("UPDATE tasks SET document=json_set(document,'$.reports[0].recorded_at',strftime('%Y-%m-%dT%H:%M:%fZ','now','-4 hours')) WHERE id=?1",[&task]).unwrap();
    let before = main_pending(&w);
    let first = sample(&mut w, 1);
    assert_eq!(main_pending(&w), before + 1);
    let mut q = question(&w, &task, "commander");
    q["options"] = json!(["Install 0123456789abcdef0123456789abcdef01234567", "Hold"]);
    w.apply("install", "worker-a", q);
    assert_eq!(main_pending(&w), before);
    w.apply("hold","commander",json!({"operation":"answer","thread":task,"question":"install","basis":thread(&w,&task)["basis"],"body":"Hold"}));
    let held = sample(&mut w, 2);
    let turn = &w.show()["goals"][0]["pulse"]["turns"][0];
    assert_eq!(turn["step"], held["reports"]["ws-report-install"]["next"]);
    assert_eq!(turn["next"], "hold");
    let goal = held["reports"]["ws-report-install"]["goal"]
        .as_str()
        .unwrap();
    let open = &held["goals"][goal]["open"][&task];
    assert_eq!(open["standing"], turn["step"]);
    assert_eq!(open["step"], turn["step"]);
    assert_eq!(w.show()["waiting"][0]["held"], true);
    assert_eq!(
        held["reports"]["ws-report-install"]["pause"]["answer"],
        "hold"
    );
    assert_eq!(
        held["reports"]["ws-report-install"]["notice"],
        first["reports"]["ws-report-install"]["notice"]
    );
    assert_eq!(main_pending(&w), before);
    w.apply("bind-judge", "worker-b", binding(1, "worker-b"));
    w.apply("reject","worker-b",json!({"operation":"assess","task":task,"expected":w.basis_for(&task),"report":"ws-report-install","verdict":"reject","summary":"Needs work.","evidence":[{"reference":"fixture","observation":"Missing check."}]}));
    assert_eq!(main_pending(&w), before);
    let after = sample(&mut w, 3);
    assert_eq!(
        after["departures"]["ws-report-install"]["assessment"]["verdict"],
        "reject"
    );
    assert_eq!(after["goals"]["ws-goal"]["accepted"], 0);
}

#[test]
fn premortem_has_no_baseline_or_wake_from_an_empty_timer_receipt() {
    let (mut w, db, _, _) = unclaimed();
    db.execute_batch(
        "UPDATE workspace_schedules SET last_result='ok' WHERE device='goal-premortem';
        INSERT INTO workspace_schedule_runs VALUES('goal-premortem',1,1,1,'ok');",
    )
    .unwrap();
    let before = w.show();
    assert_eq!(before["schedules"][0]["last_result"], "No goal evidence");
    let idle = sample(&mut w, 1);
    assert!(idle["goals"]["ws-goal"]["previous"].is_null());
    assert_eq!(idle["reports"], json!({}));
    let after = w.show();
    assert_eq!(after["comments"], before["comments"]);
    assert_eq!(after["decisions"], before["decisions"]);
    let goal = &idle["goals"]["ws-goal"];
    assert_eq!(
        goal["source"],
        before["journal"]["missions"][0]["revisions"][0]["source"]
    );
    assert_eq!(goal["open"]["ws-work"]["phase"], "ready");
    assert!(goal["latest_acceptance"].is_null());
    w.apply(
        "begin",
        "worker-a",
        json!({"operation":"take","task":"ws-work","expected":w.basis_for("ws-work")}),
    );
    let running = sample(&mut w, 2);
    let now = &running["goals"]["ws-goal"];
    assert_eq!(now["previous_open"], goal["open"]);
    assert_eq!(now["open"]["ws-work"]["owner"], "worker-a");
    assert_eq!(now["open"]["ws-work"]["phase"], "running");
    assert_eq!(now["accepted"], now["previous"]);
    assert_eq!(running["reports"], json!({}));

    assert_eq!(running["checks"], json!({}));
    // Move the first observation back one interval without waiting in real time.
    age_sample(&db, 2);
    let task = "ws-work";
    w.apply("clarify", "worker-a", question(&w, task, "commander"));
    let held = sample(&mut w, 3);
    assert_eq!(held["checks"]["ws-begin"]["state"], "paused");
    assert!(held["checks"]["ws-begin"]["notice"].is_null());
    w.apply("release","commander",json!({"operation":"answer","thread":task,"question":"clarify","basis":thread(&w,task)["basis"],"body":"Installation"}));
    let check = sample(&mut w, 4);
    let notice = &check["checks"]["ws-begin"]["notice"];
    assert_eq!(notice, "premortem-ws-begin");
    let again = sample(&mut w, 5);
    assert_eq!(again["checks"]["ws-begin"]["notice"], *notice);
    let pending_before_report = main_pending(&w);
    assert!(pending_before_report > 0);
    assert_eq!(
        w.show()["comments"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|c| c["id"] == *notice)
            .count(),
        1
    );
    w.apply("progress","worker-a",json!({"operation":"report","task":task,"expected":w.basis_for(task),"sortie":"ws-begin","summary":"Delivered.","evidence":[{"reference":"test","observation":"Observed."}],"commit":"0123456789abcdef0123456789abcdef01234567"}));
    assert_eq!(main_pending(&w) + 1, pending_before_report);
    let progressed = sample(&mut w, 6);
    assert_eq!(progressed["checks"], json!({}));
    assert_eq!(progressed["reports"]["ws-progress"]["state"], "watching");
    assert_eq!(progressed["goals"]["ws-goal"]["accepted"], 0);
}

#[test]
fn premortem_running_notice_is_retired_by_a_real_worker_wait() {
    let (mut w, db, main, _) = unclaimed();
    w.apply(
        "begin",
        "worker-a",
        json!({"operation":"take","task":"ws-work","expected":w.basis_for("ws-work")}),
    );
    let first = sample(&mut w, 1);
    assert_eq!(
        first["goals"]["ws-goal"]["open"]["ws-work"]["sortie"],
        "ws-begin"
    );
    age_sample(&db, 1);
    let second = sample(&mut w, 2);
    let notice = second["checks"]["ws-begin"]["notice"].as_str().unwrap();
    assert_eq!(notice, "premortem-ws-begin");
    let pending = main_pending(&w);
    assert!(pending > 0);
    w.apply("wait", "worker-a", json!({"operation":"wait","task":"ws-work","expected":w.basis_for("ws-work"),"sortie":"ws-begin","reason":"Waiting for a response.","resume_when":"Response received.","uncertain":false}));
    assert!(
        main_pending(&w) + 1 == pending,
        "wait must suppress the previous running notice before another sample"
    );
    let stand = Overlord::start(
        &w,
        vec![pane("%1", "codex", "fixture-worker-a", "idle", json!({}))],
    );
    w.apply(
        "probe",
        "commander",
        json!({"operation":"comment","thread":main,"body":"Receiver probe"}),
    );
    w.stop();
    w.start();
    until("main receives another message", || {
        stand
            .posts(200)
            .iter()
            .any(|p| {
                p["text"]
                    .as_str()
                    .is_some_and(|s| s.contains("Receiver probe"))
            })
            .then_some(())
    });
    assert!(
        !stand.posts(200).iter().any(|p| p["text"]
            .as_str()
            .is_some_and(|s| s.contains("sortie ws-begin"))),
        "the exact old notice must not reach main after wait"
    );
    w.stop();
    w.start();
    assert!(
        !w.show()["delivery"]["attempts"]
            .as_array()
            .unwrap()
            .iter()
            .any(|a| a["messages"]
                .as_array()
                .is_some_and(|m| m.iter().any(|m| m["id"] == notice))),
        "restart must not deliver the old notice"
    );
    w.apply(
        "continue",
        "commander",
        json!({"operation":"comment","thread":"ws-work","body":"Continue"}),
    );
    let current = thread(&w, "ws-work");
    w.apply("reassign", "worker-a", json!({"operation":"assign","thread":"ws-work","generation":current["generation"],"expected":current["basis"]["task"]["expected"],"session":"worker-b","reason":"Resume","resume_report":"ws-wait","resume_trigger":"continue"}));
    w.apply("grant-b", "commander", json!({"operation":"grant","session":"worker-b","scope":{"kind":"company"},"capabilities":["work"],"source":w.show()["comments"][0]["source"],"reason":"Fixture execution authority"}));
    w.apply(
        "begin-again",
        "worker-b",
        json!({"operation":"take","task":"ws-work","expected":w.basis_for("ws-work")}),
    );
    assert!(
        !w.show()["delivery"]["attempts"]
            .as_array()
            .unwrap()
            .iter()
            .any(|a| a["messages"]
                .as_array()
                .is_some_and(|m| m.iter().any(|m| m["id"] == notice))),
        "a new sortie must not deliver the old notice"
    );
    let changed = sample(&mut w, 3);
    assert!(
        changed["checks"]["ws-begin-again"].is_null(),
        "a new sortie needs its own baseline"
    );
    age_sample(&db, 3);
    let recurrence = sample(&mut w, 4);
    assert_eq!(
        recurrence["checks"]["ws-begin-again"]["notice"],
        "premortem-ws-begin-again"
    );
    assert!(recurrence["checks"]["ws-begin"].is_null());
}

#[test]
fn premortem_progress_check_reaches_main_once() {
    let (mut w, db, _, _) = unclaimed();
    w.apply(
        "begin",
        "worker-a",
        json!({"operation":"take","task":"ws-work","expected":w.basis_for("ws-work")}),
    );
    sample(&mut w, 1);
    age_sample(&db, 1);
    let result = sample(&mut w, 2);
    let notice = result["checks"]["ws-begin"]["notice"].as_str().unwrap();
    let pending = main_pending(&w);
    w.apply("clarify", "worker-a", question(&w, "ws-work", "commander"));
    assert_eq!(main_pending(&w) + 1, pending);
    w.apply("release", "commander", json!({"operation":"answer","thread":"ws-work","question":"clarify","basis":thread(&w,"ws-work")["basis"],"body":"Installation"}));
    assert_eq!(main_pending(&w), pending);
    let stand = Overlord::start(
        &w,
        vec![pane("%1", "codex", "fixture-worker-a", "idle", json!({}))],
    );
    w.stop();
    w.start();
    until("main sees the progress notice", || {
        let posts = stand.posts(200);
        let target = posts.iter().find(|post| {
            post["text"].as_str().is_some_and(|text| {
                text.contains("sortie ws-begin") && text.contains("owned by worker-a")
            })
        })?;
        let id = target["id"].as_str()?;
        stand.set(vec![pane(
            "%1",
            "codex",
            "fixture-worker-a",
            "idle",
            json!({"latest_request":format!("Agent Company delivery {id}")}),
        )]);
        w.show()["delivery"]["attempts"]
            .as_array()?
            .iter()
            .any(|a| {
                a["id"] == id
                    && a["seen_at"].is_string()
                    && a["messages"]
                        .as_array()
                        .is_some_and(|m| m.iter().any(|m| m["id"] == notice))
            })
            .then_some(())
    });
    let again = sample(&mut w, 3);
    assert_eq!(again["checks"]["ws-begin"]["notice"], notice);
    assert_eq!(
        stand
            .posts(200)
            .iter()
            .filter(|p| p["text"]
                .as_str()
                .is_some_and(|s| s.contains("sortie ws-begin")))
            .count(),
        1
    );
}

#[test]
fn premortem_checks_unclaimed_work_once_and_retires_it_on_take() {
    let (mut w, db, _, task) = unclaimed();
    sample(&mut w, 1);
    age_sample(&db, 1);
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
    assert_eq!(sample(&mut w, 5)["checks"], json!({}));
    age_sample(&db, 5);
    super::super::idle_offer_test::register_peer(&w, "prior-worker", &task);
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
