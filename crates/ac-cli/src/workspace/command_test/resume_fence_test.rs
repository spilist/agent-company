use super::*;

#[test]
fn restart_assignment_fences_the_exact_wait_and_newer_authorized_comment() {
    let w = Workspace::new();
    let main = start(&w);
    let (_, task) = create_work(&w, &main);
    let taken = w.apply("resume-take", "worker-a", json!({"operation":"take","task":task,"expected":thread(&w,&task)["basis"]["task"]["expected"]}));
    let expected = thread(&w, &task)["basis"]["task"]["expected"].clone();
    w.apply("resume-wait-1", "worker-a", json!({"operation":"wait","task":task,"expected":expected,"sortie":taken["result"]["key"],"reason":"Need an answer","resume_when":"Main responds","uncertain":false}));
    w.apply(
        "resume-answer",
        "commander",
        json!({"operation":"comment","thread":task,"body":"Continue"}),
    );
    let assignment = |report: &str, trigger: &str| json!({"operation":"assign","thread":task,"generation":thread(&w,&task)["generation"],"expected":thread(&w,&task)["basis"]["task"]["expected"],"session":"worker-b","reason":"Resume after answer","resume_report":report,"resume_trigger":trigger});
    w.reject(
        "resume-no-trigger",
        "worker-a",
        assignment("ws-resume-wait-1", "missing"),
    );
    w.apply("resume-wait-2", "worker-a", json!({"operation":"wait","task":task,"expected":expected,"sortie":taken["result"]["key"],"reason":"Still waiting","resume_when":"Main responds again","uncertain":false}));
    w.reject(
        "resume-stale-wait",
        "worker-a",
        assignment("ws-resume-wait-1", "resume-answer"),
    );
    w.reject(
        "resume-old-answer",
        "worker-a",
        assignment("ws-resume-wait-2", "resume-answer"),
    );
    w.apply(
        "resume-answer-2",
        "commander",
        json!({"operation":"comment","thread":task,"body":"Now continue"}),
    );
    let restart = assignment("ws-resume-wait-2", "resume-answer-2");
    let receipt = w.apply("resume-assign", "worker-a", restart.clone());
    // Reproduce the request bytes stored before seat_ready existed.
    rusqlite::Connection::open(w.store.join("journal.sqlite3"))
        .unwrap()
        .execute("UPDATE workspace_requests SET request=json_remove(request,'$.command.seat_ready') WHERE key='resume-assign'", [])
        .unwrap();
    assert_eq!(w.apply("resume-assign", "worker-a", restart), receipt);
    assert_eq!(thread(&w, &task)["session"], "worker-b");
}

#[test]
fn automatic_assignment_does_not_reopen_a_report_after_its_read() {
    let w = Workspace::new();
    let main = start(&w);
    let (_, task) = create_work(&w, &main);
    let picked = w.apply("seat-race-take", "worker-a", json!({"operation":"take","task":task,"expected":thread(&w,&task)["basis"]["task"]["expected"]}));
    let before = thread(&w, &task);
    let assignment = json!({"operation":"assign","thread":task,"generation":before["generation"],"expected":before["basis"]["task"]["expected"],"session":"worker-b","reason":"automatic start","seat_ready":true});
    w.apply("seat-race-report", "worker-a", json!({"operation":"report","task":task,"expected":before["basis"]["task"]["expected"],"sortie":picked["result"]["key"],"summary":"Done","evidence":[{"reference":"fixture","observation":"Done"}]}));
    let reported = w.show();
    w.reject("seat-race-assign", "worker-a", assignment);
    let after = w.show();
    assert_eq!(reported["journal"]["tasks"], after["journal"]["tasks"]);
    assert_eq!(thread(&w, &task)["session"], before["session"]);
}

#[test]
fn automatic_assignment_receipt_replays_after_success() {
    let w = Workspace::new();
    let main = start(&w);
    let (_, task) = create_work(&w, &main);
    let before = thread(&w, &task);
    let assignment = json!({"operation":"assign","thread":task,"generation":before["generation"],"expected":before["basis"]["task"]["expected"],"session":"worker-b","reason":"automatic start","seat_ready":true});
    let receipt = w.apply("seat-replay", "worker-a", assignment.clone());
    let after = w.show();
    assert_eq!(w.apply("seat-replay", "worker-a", assignment), receipt);
    assert_eq!(w.show()["journal"]["tasks"], after["journal"]["tasks"]);
    assert_eq!(thread(&w, &task)["session"], "worker-b");
}
