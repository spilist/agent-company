use super::*;

#[test]
fn a_blocker_waits_for_the_rerun_the_queue_already_asked_for() {
    let (q, commits) = Queue::start(&["first", "second", "third"]);
    let first = q.publish("first", &commits[0], 7);
    q.publish("second", &commits[1], 8);
    helpers::review(&q.w, &first.task(), &first.head, None);
    q.rerun(&first);
    q.judge(&first, "blocker");
    q.logged("ws-first-report waits for its requested rerun");
    q.polls();
    assert_eq!((q.posts().len(), q.holders()), (2, 2));
    q.attempt(&first, 2, "in_progress", Value::Null);
    q.repaired(&first, "검토가 막았습니다");
    assert_eq!(q.lines("cancelled"), [first.run().to_string()]);
    q.publish("third", &commits[2], 9);
}

#[test]
fn a_withdrawn_report_stops_its_own_run_before_its_lane_is_reused() {
    let (mut q, commits) = Queue::start(&["first", "second", "third"]);
    let first = q.publish("first", &commits[0], 7);
    q.publish("second", &commits[1], 8);
    q.wait("confirmed publication", || {
        q.exists("SELECT 1 FROM landing_publication_bindings WHERE report='ws-first-report' AND confirmed=1")
    });
    q.save(
        &format!("lanes/ci-{}", first.head),
        &json!({"workflow_runs":[]}),
    );
    q.w.apply(
        "withdraw-first",
        "commander",
        json!({"operation":"cancel","task":"ws-first-task",
        "expected":q.w.basis_for("ws-first-task"),"reason":"Withdraw before GitHub lists the run"}),
    );
    q.logged("ws-first-report held. Its Verify run is not listed yet");
    q.restart();
    q.polls();
    assert_eq!((q.posts().len(), q.holders()), (2, 2));
    fs::write(q.root.join("same-head"), "").unwrap();
    q.ci(&first, "in_progress", Value::Null);
    fs::remove_file(q.root.join("same-head")).unwrap();
    q.publish("third", &commits[2], 9);
    assert_eq!(q.lines("cancelled"), [first.run().to_string()]);
}

#[test]
fn closing_a_pull_request_stops_its_run_before_its_lane_is_reused() {
    let (q, commits) = Queue::start(&["first", "second", "third", "fourth"]);
    let first = q.publish("first", &commits[0], 7);
    let second = q.publish("second", &commits[1], 8);
    q.wait("confirmed publications", || {
        q.exists("SELECT 1 FROM landing_publication_bindings WHERE confirmed=1 GROUP BY confirmed HAVING count(*)=2")
    });
    fs::write(q.root.join("refuse-cancel"), "").unwrap();
    q.close(&first);
    q.wait("refused stop", || !q.lines("refused").is_empty());
    q.w.apply(
        "withdraw-second",
        "commander",
        json!({"operation":"cancel","task":"ws-second-task",
        "expected":q.w.basis_for("ws-second-task"),"reason":"Withdraw a closed integration"}),
    );
    q.close(&second);
    q.logged("Withdrawn report ws-second-report held");
    q.polls();
    assert_eq!((q.posts().len(), q.holders()), (2, 2));
    fs::remove_file(q.root.join("refuse-cancel")).unwrap();
    q.wait("both stopped", || q.lines("cancelled").len() == 2);
    let mut stopped = q.lines("cancelled");
    stopped.sort();
    assert_eq!(stopped, [first.run().to_string(), second.run().to_string()]);
    q.wait("both lanes reused", || q.posts().len() == 4);
}

#[test]
fn a_blocker_frees_its_lane_when_another_run_shares_its_head() {
    let (q, commits) = Queue::start(&["first", "second", "third"]);
    let first = q.publish("first", &commits[0], 7);
    q.publish("second", &commits[1], 8);
    helpers::review(&q.w, &first.task(), &first.head, None);
    fs::write(q.root.join("same-head"), "").unwrap();
    q.ci(&first, "in_progress", Value::Null);
    fs::remove_file(q.root.join("same-head")).unwrap();
    q.judge(&first, "blocker");
    q.repaired(&first, "검토가 막았습니다");
    assert_eq!(q.lines("cancelled"), [first.run().to_string()]);
    q.publish("third", &commits[2], 9);
}
