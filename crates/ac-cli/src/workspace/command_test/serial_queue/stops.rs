use super::*;

impl Queue {
    fn markers(&self) -> Vec<std::path::PathBuf> {
        fs::read_dir(&self.w.store)
            .unwrap()
            .flatten()
            .filter(|entry| {
                let name = entry.file_name();
                name.to_string_lossy()
                    .starts_with("landing-github-pr-create-")
            })
            .map(|entry| entry.path())
            .collect()
    }

    fn confirmed(&self, count: usize) {
        self.wait("confirmed publications", || {
            self.exists(&format!("SELECT 1 FROM landing_publication_bindings WHERE confirmed=1 GROUP BY confirmed HAVING count(*)={count}"))
        });
    }

    fn withdraw(&mut self, name: &str) {
        let task = format!("ws-{name}-task");
        let expected = self.w.basis_for(&task);
        self.w.apply(
            &format!("withdraw-{name}"),
            "commander",
            json!({"operation":"cancel","task":task,"expected":expected,"reason":"Withdraw this report"}),
        );
    }
}

#[test]
fn a_blocker_frees_its_lane_only_once_its_run_has_stopped() {
    let (mut q, commits) = Queue::start(&["first", "second", "third", "fourth"]);
    let first = q.publish("first", &commits[0], 7);
    let second = q.publish("second", &commits[1], 8);
    helpers::review(&q.w, &first.task(), &first.head, None);
    q.rerun(&first);
    q.judge(&first, "blocker");
    q.logged("ws-first-report waits for its requested rerun");
    q.polls();
    assert_eq!((q.posts().len(), q.holders()), (2, 2));
    fs::write(q.root.join("refuse-cancel"), "").unwrap();
    q.attempt(&first, 2, "in_progress", Value::Null);
    q.wait("refused stop", || !q.lines("refused").is_empty());
    q.polls();
    assert_eq!((q.posts().len(), q.holders()), (2, 2));
    fs::remove_file(q.root.join("refuse-cancel")).unwrap();
    q.repairing(&first);
    assert_eq!(q.lines("cancelled"), [first.run.to_string()]);
    q.publish("third", &commits[2], 9);

    fs::write(q.root.join("refuse-cancel"), "").unwrap();
    let before = q.lines("refused").len();
    q.judge(&second, "blocker");
    q.wait("second stop", || q.lines("refused").len() > before);
    q.w.stop();
    q.ci(&second, "completed", json!("cancelled"));
    q.w.start();
    q.repairing(&second);
    q.publish("fourth", &commits[3], 10);
    assert!(q.sent().is_none() && q.lines("merges").is_empty());
}

#[test]
fn a_withdrawn_report_keeps_its_lane_until_its_own_run_stops_or_never_starts() {
    let (mut q, commits) = Queue::start(&["first", "second", "third", "fourth"]);
    let first = q.publish("first", &commits[0], 7);
    let second = q.publish("second", &commits[1], 8);
    q.confirmed(2);
    for lane in [&first, &second] {
        q.save(&q.file("ci", &lane.head), &json!({"workflow_runs":[]}));
        q.withdraw(lane.name);
    }
    for lane in [&first, &second] {
        q.logged(&format!(
            "{} held. Its Verify run is not listed yet",
            lane.report()
        ));
    }
    q.restart();
    q.polls();
    assert_eq!((q.posts().len(), q.holders()), (2, 2));
    fs::write(q.root.join("same-head"), "").unwrap();
    q.ci(&first, "in_progress", Value::Null);
    fs::remove_file(q.root.join("same-head")).unwrap();
    q.publish("third", &commits[2], 9);
    assert_eq!(q.lines("cancelled"), [first.run.to_string()]);
    assert_eq!((q.posts().len(), q.holders()), (3, 2));
    let mut old = second.pr.clone();
    old["created_at"] = json!("2026-12-01T00:00:00Z");
    q.save(old["head"]["ref"].as_str().unwrap(), &old);
    q.publish("fourth", &commits[3], 10);
    assert_eq!(q.lines("cancelled"), [first.run.to_string()]);
}

#[test]
fn closing_a_pull_request_stops_its_run_before_its_lane_is_reused() {
    let (mut q, commits) = Queue::start(&["first", "second", "third", "fourth", "fifth"]);
    let first = q.publish("first", &commits[0], 7);
    let second = q.publish("second", &commits[1], 8);
    q.confirmed(2);
    fs::write(q.root.join("refuse-cancel"), "").unwrap();
    q.close(&first);
    q.wait("refused stop", || !q.lines("refused").is_empty());
    q.withdraw("second");
    q.close(&second);
    q.logged("Withdrawn report ws-second-report held");
    q.polls();
    assert_eq!((q.posts().len(), q.holders()), (2, 2));
    fs::remove_file(q.root.join("refuse-cancel")).unwrap();
    q.wait("both stopped", || q.lines("cancelled").len() == 2);
    let mut stopped = q.lines("cancelled");
    stopped.sort();
    assert_eq!(stopped, [first.run.to_string(), second.run.to_string()]);
    q.wait("both lanes reused", || q.posts().len() == 4);
    let mut third = q.integration("third", &commits[2], 9);
    third.pr["state"] = json!("closed");
    third.pr["merged_at"] = Value::Null;
    q.expose(&third, &json!([]));
    q.publish("fifth", &commits[4], 11);
    assert_eq!(q.lines("cancelled").len(), 2);
}

#[test]
fn a_ready_sibling_losing_its_review_does_not_strand_a_lost_creation() {
    let (q, commits) = Queue::start(&["first", "second", "third"]);
    q.wait("creation without a reply", || {
        q.created(&commits[0]).is_some()
    });
    let second = q.publish("second", &commits[1], 8);
    q.judge(&second, "pass");
    fs::write(q.root.join("gate-comments"), "").unwrap();
    q.verify(&second);
    let gated = q.root.join("gated");
    loop {
        q.wait("comment read", || gated.exists());
        if q.exists("SELECT 1 FROM landing_install_fence WHERE report='ws-second-report'") {
            break;
        }
        fs::remove_file(&gated).unwrap();
    }
    let markers = || q.markers().len();
    assert_eq!(markers(), 1);
    q.reply(&second, "One more question about this change.");
    fs::remove_file(q.root.join("gate-comments")).unwrap();
    fs::remove_file(&gated).unwrap();
    q.logged("Main review required for ws-second-task");
    fs::write(q.root.join("gate-lookup"), "").unwrap();
    let branch = q.created(&commits[0]).unwrap().0;
    let mut free = false;
    let mut turns = 0;
    while !free && turns < 4 {
        q.wait("publication lookup", || gated.exists());
        if fs::read_to_string(&gated).unwrap() == branch {
            turns += 1;
            free = !q.exists("SELECT 1 FROM landing_install_fence");
        }
        if !free {
            fs::remove_file(&gated).unwrap();
        }
    }
    assert!(free, "another report's marker holds the merge fence");
    fs::remove_file(q.root.join("gate-lookup")).unwrap();
    fs::remove_file(&gated).unwrap();
    assert_eq!(markers(), 1);

    let first = q.publish("first", &commits[0], 7);
    q.wait("reconciled creation", || markers() == 0);
    q.judge(&first, "blocker");
    q.repairing(&first);
    q.publish("third", &commits[2], 9);
    assert!(q.sent().is_none() && q.lines("merges").is_empty());
}

#[test]
fn two_reports_withdrawn_before_github_answered_return_both_lanes() {
    let (mut q, commits) = Queue::start(&["first", "second", "third", "fourth"]);
    fs::write(q.root.join("fail-lookup"), "").unwrap();
    q.wait("two bound publications", || {
        q.exists("SELECT 1 FROM sqlite_master WHERE name='landing_checks'")
            && q.exists("SELECT 1 FROM (SELECT count(*) n FROM landing_checks WHERE json_extract(snapshot,'$.binding.head') IS NOT NULL) WHERE n=2")
    });
    q.withdraw("first");
    q.withdraw("second");
    q.restart();
    for name in ["first", "second"] {
        q.logged(&format!("Withdrawn report ws-{name}-report keeps"));
    }
    assert_eq!((q.posts().len(), q.markers().len(), q.holders()), (0, 0, 2));
    fs::remove_file(q.root.join("fail-lookup")).unwrap();
    q.publish("third", &commits[2], 7);
    q.publish("fourth", &commits[3], 8);
    assert_eq!((q.posts().len(), q.holders()), (2, 2));
}

#[test]
fn withdrawn_lost_creations_return_their_lanes_once_listed_or_expired() {
    let (mut q, commits) = Queue::start(&["first", "second", "third", "fourth"]);
    q.wait("creations without a reply", || q.markers().len() == 2);
    q.withdraw("first");
    q.withdraw("second");
    q.restart();
    for name in ["first", "second"] {
        q.logged(&format!("Withdrawn report ws-{name}-report keeps"));
    }
    assert_eq!((q.posts().len(), q.holders()), (2, 2));
    let first = q.publish("first", &commits[0], 7);
    q.publish("third", &commits[2], 9);
    assert_eq!(q.lines("cancelled"), [first.run.to_string()]);
    let (_, head) = q.created(&commits[1]).unwrap();
    let lost = q
        .markers()
        .into_iter()
        .find(|marker| fs::read_to_string(marker).is_ok_and(|text| text.contains(&head)))
        .unwrap();
    let past = std::time::SystemTime::now() - std::time::Duration::from_secs(1800);
    let marker = fs::File::options().write(true).open(lost).unwrap();
    marker.set_modified(past).unwrap();
    q.publish("fourth", &commits[3], 10);
    assert_eq!((q.posts().len(), q.holders()), (4, 2));
}

#[test]
fn a_withdrawn_pull_request_seen_once_keeps_its_lane_when_it_is_not_listed() {
    let (mut q, commits) = Queue::start(&["first", "second", "third"]);
    q.wait("creations without a reply", || q.markers().len() == 2);
    q.withdraw("first");
    fs::write(q.root.join("refuse-cancel"), "").unwrap();
    let first = q.publish("first", &commits[0], 7);
    q.wait("refused stop", || !q.lines("refused").is_empty());
    assert_eq!(q.markers().len(), 1);
    let branch = first.pr["head"]["ref"].as_str().unwrap();
    fs::remove_file(q.root.join(branch)).unwrap();
    q.logged("ws-first-report held. Its confirmed PR is not listed");
    let before = q.lines("missing-pr").len();
    q.restart();
    q.wait("later lookups", || {
        q.lines("missing-pr").len() >= before + 4
    });
    assert_eq!((q.posts().len(), q.holders()), (2, 2));
    fs::remove_file(q.root.join("refuse-cancel")).unwrap();
    q.save(branch, &first.pr);
    q.publish("third", &commits[2], 9);
    assert_eq!(q.lines("cancelled"), [first.run.to_string()]);
}
