use super::*;

#[path = "overtaken.rs"]
mod overtaken;
#[path = "stops.rs"]
mod stops;

#[test]
fn a_failed_integration_frees_only_its_own_lane_and_a_merge_strands_the_other() {
    let (mut q, commits) = Queue::start(&["first", "second", "third+second"]);
    let first = q.publish("first", &commits[0], 7);
    let second = q.publish("second", &commits[1], 8);
    q.wait("both running", || {
        [&first, &second]
            .iter()
            .all(|lane| helpers::pending(&q.root, &lane.head) > 0)
    });
    q.restart();
    q.polls();
    assert_eq!((q.posts().len(), q.holders()), (2, 2), "two lanes at most");

    q.fail(&first);
    q.repaired(&first, "rust");
    let third = q.publish("third", &commits[2], 9);
    assert_eq!((q.posts().len(), q.holders()), (3, 2));
    assert!(
        q.lines("cancelled").is_empty(),
        "a finished run needs no stop"
    );

    q.judge(&second, "pass");
    q.verify(&second);
    q.wait("merge request", || q.sent().is_some());
    assert_eq!(q.sent().unwrap(), second.head);
    q.judge(&third, "pass");
    q.verify(&third);
    q.restart();
    q.wait("unconfirmed merge", || {
        q.lines("server.stderr")
            .iter()
            .any(|line| line.contains("Merge unconfirmed"))
    });
    assert_eq!(q.lines("merges").len(), 1);
    q.ci(&third, "in_progress", Value::Null);

    let activating = q.root.join("unit-status.fixture");
    fs::write(&activating, "unit-activating").unwrap();
    q.merged(&second);
    q.wait("installation reserved", || {
        q.w.store.join("landing-install.json").exists()
    });
    q.polls();
    assert!(q.lines("cancelled").is_empty());
    assert!(q.exists(
        "SELECT 1 FROM landing_checks WHERE report='ws-third-report' AND json_extract(snapshot,'$.publishing')=1"
    ));
    fs::remove_file(activating).unwrap();
    q.installed();
    q.repaired(&third, "conflicts with main");
    assert_eq!(q.lines("cancelled"), [third.run.to_string()]);
    assert_eq!((q.posts().len(), q.lines("merges").len()), (3, 1));
}

#[test]
fn when_both_pass_one_merges_and_the_other_is_checked_and_judged_again_on_new_main() {
    let (mut q, commits) = Queue::start(&["first", "second", "foreign"]);
    let mut lanes = vec![
        q.publish("first", &commits[0], 7),
        q.publish("second", &commits[1], 8),
    ];
    for lane in &lanes {
        q.judge(lane, "pass");
    }
    for lane in &lanes {
        q.verify(lane);
    }
    q.wait("merge request", || q.sent().is_some());
    let winner = lanes.remove(usize::from(q.sent().unwrap() == lanes[1].head));
    let loser = lanes.remove(0);
    assert_eq!(q.sent().unwrap(), winner.head);
    q.restart();
    q.merged(&winner);
    q.installed();

    let commit = &commits[usize::from(loser.name == "second")];
    let again = q.publish(loser.name, commit, 10);
    assert_ne!(again.head, loser.head);
    q.verify(&again);
    q.restart();
    helpers::review(&q.w, &again.task(), &again.head, None);
    q.polls();
    assert!(
        q.sent().is_none(),
        "the earlier pass covers the earlier base only"
    );
    q.judge(&again, "pass");
    q.wait("second merge request", || q.sent().is_some());
    assert_eq!(q.sent().unwrap(), again.head);
    q.merged(&again);
    q.installed();
    assert_eq!(q.lines("merges").len(), 2);
    assert_eq!(q.posts().len(), 3);
    assert!(q.repo.join("first").exists() && q.repo.join("second").exists());

    for (name, refused) in [
        ("third", "AC_LANDING_GITHUB_REPO=owner/repo"),
        ("fourth", "AC_LANDING_MANAGED_INSTALL=0"),
    ] {
        fs::write(q.root.join("builtin-landing"), refused).unwrap();
        q.restart();
        review_wait::deliver(&mut q.w, &q.repo, name, "main", &[name]);
        q.restart();
        q.logged("Landing serves only the ac queue");
    }
    for table in ["landing_progress", "landing_checks"] {
        assert!(!q.exists(&format!(
            "SELECT 1 FROM {table} WHERE report IN ('ws-foreign-report','ws-third-report','ws-fourth-report')"
        )));
    }
}

#[test]
fn a_failed_screen_capture_does_not_stop_the_other_lane() {
    for (failure, evidence) in [
        ("product-observation", "invalid"),
        ("pause-driver", "unavailable"),
    ] {
        let (q, commits) = Queue::start(&["first+web/second", "second"]);
        let first = q.publish("first", &commits[0], 7);
        let second = q.publish("second", &commits[1], 8);
        q.save(
            "lanes/files-7",
            &json!([{"filename":"web/second","status":"added"}]),
        );
        screen::photos_and_link(&q.root);
        fs::write(q.root.join(failure), "").unwrap();
        let (merge, _) = q.merge_of(&first);
        run(
            &q.repo,
            &[
                "push",
                "-q",
                "origin",
                &format!("+{merge}:refs/pull/7/merge"),
            ],
        );
        q.judge(&first, "pass");
        q.verify(&first);
        let captures = q.repo.join(".git/ac-screens");
        let recorded = match evidence {
            "invalid" => captures.join(format!("{merge}.invalid.json")),
            _ => captures.join(&merge).join("screens.json"),
        };
        q.wait("failed capture", || recorded.exists());
        q.judge(&second, "pass");
        q.verify(&second);
        q.wait("other lane merges", || q.sent().is_some());
        assert_eq!(q.sent().unwrap(), second.head, "{failure}");
    }
}
