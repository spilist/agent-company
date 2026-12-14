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

#[test]
fn premortem_follows_report_through_install_wait_delivery_and_assessment() {
    let (mut w, task) = one_question::reported_install();
    let db = Connection::open(w.store.join("journal.sqlite3")).unwrap();
    let report = "ws-report-install";
    let first = sample(&mut w, 1);
    assert_eq!(first["reports"][report]["state"], "watching");
    assert_eq!(w.show()["schedules"][0]["interval_seconds"], 10800);
    db.execute("UPDATE tasks SET document=json_set(document,'$.reports[0].recorded_at',strftime('%Y-%m-%dT%H:%M:%fZ','now','-3 hours')) WHERE id=?1",[&task]).unwrap();
    let mut q = question(&w, &task, "commander");
    let install = "Install 0123456789abcdef0123456789abcdef01234567";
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
                text.contains("Goal premortem")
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
    let main = w.show()["threads"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["target"]["kind"] == "main")
        .unwrap()["id"]
        .clone();
    let pending = |w: &Workspace| {
        w.show()["delivery"]["pending"]
            .as_array()
            .unwrap()
            .iter()
            .find(|v| v["thread"] == main)
            .and_then(|v| v["count"].as_u64())
            .unwrap_or(0)
    };
    let before = pending(&w);
    let first = sample(&mut w, 1);
    assert_eq!(pending(&w), before + 1);
    let mut q = question(&w, &task, "commander");
    q["options"] = json!(["Install 0123456789abcdef0123456789abcdef01234567", "Hold"]);
    w.apply("install", "worker-a", q);
    assert_eq!(pending(&w), before);
    w.apply("hold","commander",json!({"operation":"answer","thread":task,"question":"install","basis":thread(&w,&task)["basis"],"body":"Hold"}));
    let held = sample(&mut w, 2);
    assert_eq!(
        held["reports"]["ws-report-install"]["pause"]["answer"],
        "hold"
    );
    assert_eq!(
        held["reports"]["ws-report-install"]["notice"],
        first["reports"]["ws-report-install"]["notice"]
    );
    assert_eq!(pending(&w), before);
    w.apply("bind-judge", "worker-b", binding(1, "worker-b"));
    w.apply("reject","worker-b",json!({"operation":"assess","task":task,"expected":w.basis_for(&task),"report":"ws-report-install","verdict":"reject","summary":"Needs work.","evidence":[{"reference":"fixture","observation":"Missing check."}]}));
    assert_eq!(pending(&w), before);
    let after = sample(&mut w, 3);
    assert_eq!(
        after["departures"]["ws-report-install"]["assessment"]["verdict"],
        "reject"
    );
    assert_eq!(after["goals"]["ws-goal"]["accepted"], 0);
}

#[test]
fn premortem_has_no_baseline_or_wake_from_an_empty_timer_receipt() {
    let mut w = Workspace::new();
    let main = start(&w);
    create_work(&w, &main);
    let db = Connection::open(w.store.join("journal.sqlite3")).unwrap();
    until("premortem registration", || {
        db.prepare("SELECT 1 FROM workspace_schedules WHERE device='goal-premortem'")
            .unwrap()
            .exists([])
            .unwrap()
            .then_some(())
    });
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
}
