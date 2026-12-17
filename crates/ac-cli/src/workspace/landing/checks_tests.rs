use super::*;
use serde_json::json;

fn ordinary(_: &Work, check: &Value) -> Priority {
    Priority::Eligible(default_rank(check))
}

fn queue(names: &[&str]) -> Vec<(String, Work)> {
    names
        .iter()
        .map(|name| {
            (
                String::new(),
                Work {
                    task: format!("{name}-task"),
                    report: format!("{name}-report"),
                    commit: "a".repeat(40),
                },
            )
        })
        .collect()
}

fn deliver(db: &Connection, names: &[&str]) -> Vec<(String, Work)> {
    let items = queue(names);
    for (_, work) in &items {
        db.execute("INSERT INTO journal(key) VALUES(?1)", [&work.report])
            .unwrap();
    }
    items
}

fn open() -> (tempfile::TempDir, Connection) {
    let dir = tempfile::tempdir().unwrap();
    let db = Connection::open(dir.path().join("journal.sqlite3")).unwrap();
    db.execute_batch(
            "CREATE TABLE landing_progress(task TEXT PRIMARY KEY, report TEXT NOT NULL, status TEXT NOT NULL, attempts INTEGER NOT NULL DEFAULT 0);
             CREATE TABLE landing_install_fence(task TEXT PRIMARY KEY, report TEXT NOT NULL, merged_commit TEXT NOT NULL);",
        )
        .unwrap();
    db.execute_batch("CREATE TABLE journal(sequence INTEGER PRIMARY KEY, key TEXT UNIQUE);")
        .unwrap();
    prepare_turns(&db).unwrap();
    prepare(&db).unwrap();
    (dir, db)
}

#[test]
fn a_recorded_publication_resumes_and_the_fence_owner_keeps_the_lane() {
    let (_dir, db) = open();
    let ready = json!({"ready":true});
    let mut items = deliver(&db, &["first", "second", "third"]);
    select(&db, &mut items, false, ordinary).unwrap();
    assert_eq!(items.len(), 1, "one publication lane");
    assert_eq!(items[0].1.report, "first-report");
    assert_eq!(snapshot(&db, &items[0].1).unwrap()["publishing"], true);
    // A restart or another pass resumes the recorded holder before anything else.
    let mut items = queue(&["first", "second", "third"]);
    record(&db, &items[1].1, &json!({"check":ready})).unwrap();
    select(&db, &mut items, false, ordinary).unwrap();
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].1.report, "first-report");
    // The holder reaching final validation keeps the lane through the reservation.
    let holder = items.remove(0).1;
    record(&db, &holder, &json!({"check":ready})).unwrap();
    assert_eq!(snapshot(&db, &holder).unwrap()["publishing"], true);
    assert!(!reserve(&db, &holder, &ready).unwrap());
    let mut items = queue(&["first", "second", "third"]);
    select(&db, &mut items, false, ordinary).unwrap();
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].1.report, holder.report);
    assert!(reserve(&db, &holder, &ready).unwrap());
    assert!(reserve(&db, &queue(&["second"])[0].1, &ready).is_err());
    // An owner that is no longer a candidate is reconciled, not silently dropped.
    assert!(select(&db, &mut queue(&["second"]), true, ordinary).is_err());
}

#[test]
fn unreadable_candidate_is_reported_and_skipped_without_erasing_its_check() {
    let (_dir, db) = open();
    let mut items = deliver(&db, &["broken", "healthy", "scalar"]);
    db.execute_batch(
        "INSERT INTO landing_checks VALUES('broken-report','{'),('scalar-report','42')",
    )
    .unwrap();
    let holds = select(&db, &mut items, false, ordinary).unwrap();
    assert_eq!(holds.len(), 2);
    assert!(holds[0].contains("broken-report"));
    assert!(holds[1].contains("scalar-report"));
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].1.report, "healthy-report");
    assert!(snapshot(&db, &queue(&["broken"])[0].1).is_err());
}

#[test]
fn unreadable_fenced_owner_stops_publication() {
    let (_dir, db) = open();
    let mut items = queue(&["healthy", "owner"]);
    let owner = items[1].1.clone();
    reserve(&db, &owner, &json!({"ready":true})).unwrap();
    db.execute_batch("INSERT INTO landing_checks VALUES('owner-report','{')")
        .unwrap();
    recover(&db, &items, true, false).unwrap();
    assert!(select(&db, &mut items, true, ordinary).is_err());
    assert!(reserve(&db, &owner, &json!({"ready":true})).unwrap());
    assert!(snapshot(&db, &queue(&["healthy"])[0].1).unwrap().is_null());
}

#[test]
fn claims_rotate_behind_waiters_and_ahead_of_later_deliveries() {
    for arriving in [false, true] {
        let (dir, mut db) = open();
        let mut waiting = deliver(&db, &["A", "B"]);
        if !arriving {
            waiting.extend(deliver(&db, &["C"]));
        }
        let mut order = Vec::new();
        for name in ["C", "D", "E", "F", "G", "H", "I", "J"] {
            let mut items = waiting.clone();
            items.reverse();
            select(&db, &mut items, false, ordinary).unwrap();
            let chosen = items.remove(0).1;
            order.push(chosen.report.clone());
            // A ready report fails final validation before any merge request is sent.
            let ready = json!({"ready":true});
            record(&db, &chosen, &json!({"check":ready})).unwrap();
            reserve(&db, &chosen, &ready).unwrap();
            record(
                &db,
                &chosen,
                &json!({"terminal_hold":true,"hold_reason":"not mergeable"}),
            )
            .unwrap();
            drop(db);
            db = Connection::open(dir.path().join("journal.sqlite3")).unwrap();
            if arriving {
                waiting.extend(deliver(&db, &[name]));
            }
            recover(&db, &waiting, false, false).unwrap();
        }
        let expected = if arriving {
            ["A", "B", "A", "C", "B", "D", "A", "E"]
        } else {
            ["A", "B", "C", "A", "B", "C", "A", "B"]
        };
        assert_eq!(order, expected.map(|name| format!("{name}-report")));
    }
}

fn attempts(db: &Connection, report: &str) -> i64 {
    db.query_row(
        "SELECT attempts FROM landing_progress WHERE report=?1",
        [report],
        |row| row.get(0),
    )
    .unwrap()
}

#[test]
fn a_new_report_restarts_the_task_attempt_count() {
    let (_dir, db) = open();
    let first = deliver(&db, &["first"])[0].1.clone();
    for _ in 0..2 {
        let mut items = vec![(String::new(), first.clone())];
        select(&db, &mut items, false, ordinary).unwrap();
        yield_lane(&db, &items[0].1).unwrap();
    }
    assert_eq!(attempts(&db, "first-report"), 2);
    let mut items = deliver(&db, &["waiting", "second"]);
    items[1].1.task = first.task;
    items.reverse();
    let mut both = items.clone();
    select(&db, &mut both, false, ordinary).unwrap();
    assert_eq!(both[0].1.report, "waiting-report");
    yield_lane(&db, &both[0].1).unwrap();
    select(&db, &mut items, false, ordinary).unwrap();
    assert_eq!(attempts(&db, "second-report"), 1);
}

/// Five reports on one base, merged one at a time. The queue before this change published
/// every active report on whatever base was current; the lane publishes each report once.
#[test]
fn five_report_ordering_experiment_counts_publications_and_wait() {
    // Exercise the database selection with five reports and a moving base.
    let (_dir, db) = open();
    let names = ["first", "second", "third", "fourth", "fifth"];
    let mut remaining = deliver(&db, &names);
    let mut publications = Vec::new();
    while !remaining.is_empty() {
        let base = publications.len();
        let mut items = remaining.clone();
        select(&db, &mut items, false, ordinary).unwrap();
        assert_eq!(items.len(), 1, "at most one publication per base");
        let chosen = items.remove(0).1;
        remaining.retain(|(_, work)| work.report != chosen.report);
        publications.push((chosen.report.clone(), base));
        record(&db, &chosen, &json!({"action":"done"})).unwrap();
    }
    assert_eq!(publications.len(), 5, "one publication per report");
    assert_eq!(
        publications
            .iter()
            .map(|(report, _)| report.clone())
            .collect::<Vec<_>>(),
        names.map(|name| format!("{name}-report"))
    );
    // The model keeps the delivery order; the earlier all-candidate rule also completed in
    // delivery order while repeating every waiting report's verification on each moved base.
    // Two parked decisions before three routine reports: the lane skips the parked head, and a
    // policy that always takes the oldest instead makes no progress at all.
    let mut items = queue(&names);
    let two_parked = |work: &Work, check: &Value| {
        if matches!(work.report.as_str(), "first-report" | "second-report") {
            Priority::Parked(None)
        } else {
            ordinary(work, check)
        }
    };
    for name in &names[..2] {
        record(
            &db,
            &queue(&[name])[0].1,
            &json!({"check":{"ready":false,"head":"b".repeat(40)}}),
        )
        .unwrap();
    }
    select(&db, &mut items, false, two_parked).unwrap();
    assert_eq!(items.len(), 1);
    assert!(matches!(items[0].1.report.as_str(), "third-report"));
}

fn status(clear: bool, needs_main: bool, reviewed: bool, base: Base) -> Status {
    Status {
        clear,
        approved: clear,
        needs_main,
        reviewed,
        base,
    }
}

/// The truth table is `serialParked` in Landing.lean. Only the adapter around it is local:
/// the pre-upgrade preflight, the Base mapping and the bound over the other reports.
#[test]
fn the_adapter_keeps_preflight_unknown_bases_and_the_bound() {
    // A pre-upgrade check without a receipt resumes preflight once, only on the current base.
    assert!(!status(false, true, false, Base::Current).parked(true));
    assert!(status(false, true, false, Base::Unknown).parked(false));
    assert!(status(false, true, true, Base::Unknown).parked(false));
    let awaiting = ["first-report".to_owned()];
    // Without a survey, or with another report awaiting, nothing re-enters.
    assert!(other_awaiting(None, "second-report"));
    assert!(other_awaiting(Some(&awaiting), "second-report"));
    // The awaiting report itself does not block its own re-entry.
    assert!(!other_awaiting(Some(&awaiting), "first-report"));
    assert!(!other_awaiting(Some(&[]), "second-report"));
    // A check that cannot be read counts as awaiting; a cleared or held one does not.
    let reports = ["broken", "held", "waiting"].map(|n| format!("{n}-report"));
    let statuses: [std::result::Result<Option<Status>, ()>; 3] = [
        Err(()),
        Ok(Some(status(false, false, true, Base::Unknown))),
        Ok(Some(status(false, true, true, Base::Current))),
    ];
    let found = awaiting_of(reports.iter().zip(statuses));
    assert_eq!(found, ["broken-report", "waiting-report"]);
}

#[test]
fn only_local_history_that_descends_from_the_base_counts_as_moved() {
    let dir = tempfile::tempdir().unwrap();
    let repo = dir.path();
    let git = |args: &[&str]| crate::slots::line(repo, args).unwrap();
    git(&["init", "-qb", "main"]);
    git(&["config", "user.name", "Worker"]);
    git(&["config", "user.email", concat!("worker@", "example.test")]);
    let commit = |name: &str| {
        std::fs::write(repo.join(name), name).unwrap();
        git(&["add", name]);
        git(&["commit", "-qm", name]);
        git(&["rev-parse", "HEAD"])
    };
    let parked = commit("parked");
    let main = commit("merged");
    git(&["switch", "-qc", "rewound", &parked]);
    let elsewhere = commit("elsewhere");
    assert_eq!(relation(repo, &parked, &parked), Base::Current);
    assert_eq!(relation(repo, &parked, &main), Base::Moved);
    // A rewound or replaced main, or an unknown object, is not evidence of a move.
    assert_eq!(relation(repo, &main, &parked), Base::Unknown);
    assert_eq!(relation(repo, &main, &elsewhere), Base::Unknown);
    assert_eq!(relation(repo, &"0".repeat(40), &main), Base::Unknown);
}

#[test]
fn only_a_current_answer_gets_one_recheck_before_fresh_reports() {
    let (dir, db) = open();
    let work = Work {
        task: "task".into(),
        report: "report".into(),
        commit: "a".repeat(40),
    };
    db.execute("INSERT INTO journal(key) VALUES('report')", [])
        .unwrap();
    deliver(
        &db,
        &["first", "second", "third", "fourth", "ready", "fifth"],
    );
    let (answered, check) = manual::tests::parked_choice(true);
    let base = check["base"].as_str().unwrap();
    for _ in 0..2 {
        claim(&db, &work).unwrap();
        record(&db, &work, &json!({"check":check})).unwrap();
    }
    let turn = |view: Value, main: &str, fresh: &str| {
        let pass = Pass::default();
        pass.view.set(Ok(view)).unwrap();
        pass.main.set(Ok(main.into())).unwrap();
        let mut items = queue(&[fresh]);
        items.push((String::new(), work.clone()));
        select(&db, &mut items, false, |w, c| {
            pass.priority(Some(&db), dir.path(), "main", w, c).unwrap()
        })
        .unwrap();
        assert_eq!(items.len(), 1);
        let chosen = items.remove(0).1;
        let saved = snapshot(&db, &chosen).unwrap();
        assert_eq!(saved["publishing"], true);
        if chosen.report == work.report {
            assert_eq!(saved, json!({"publishing":true}));
        }
        record(&db, &chosen, &json!({"terminal_hold":true})).unwrap();
        chosen.report
    };
    let (routine, _) = manual::tests::parked_choice(false);
    assert_eq!(turn(routine, base, "first"), "first-report");
    assert_eq!(
        turn(answered.clone(), &"f".repeat(40), "second"),
        "second-report"
    );
    let mut revised = answered.clone();
    revised["comments"][0]["amended"] = json!({});
    assert_eq!(turn(revised, base, "third"), "third-report");
    let mut stale = answered.clone();
    stale["questions"][0]["basis"]["task"]["report"] = json!("old");
    assert_eq!(turn(stale, base, "fourth"), "fourth-report");
    let ready = queue(&["ready"]).remove(0).1;
    record(&db, &ready, &json!({"check":{"ready":true}})).unwrap();
    assert_eq!(turn(answered.clone(), base, "ready"), "ready-report");
    assert_eq!(turn(answered.clone(), base, "fifth"), "report");
    assert_eq!(attempts(&db, &work.report), 3);
    assert_eq!(turn(answered, base, "fifth"), "fifth-report");
}
