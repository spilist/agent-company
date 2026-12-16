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
