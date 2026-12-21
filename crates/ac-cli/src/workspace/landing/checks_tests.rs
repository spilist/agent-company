use super::*;
use serde_json::json;

fn ordinary(_: &Work, check: &Value) -> Priority {
    Priority::Eligible(default_rank(check))
}

/// The operator's single lane, where each rule of order shows one report at a time.
fn select(
    db: &Connection,
    candidates: &mut Vec<(String, Work)>,
    guarded: bool,
    priority: impl FnMut(&Work, &Value) -> Priority,
) -> Result<Vec<String>> {
    super::select(db, candidates, guarded, true, priority)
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
fn uncertain_publication_keeps_its_lane_on_preflight_failure() {
    let (_dir, db) = open();
    let work = deliver(&db, &["first"])[0].1.clone();
    claim(&db, &work).unwrap();
    yield_if_unstarted(&db, &work).unwrap();
    assert!(snapshot(&db, &work).unwrap().is_null());
    claim(&db, &work).unwrap();
    bind(&db, &work, &"a".repeat(40), &"b".repeat(40)).unwrap();
    yield_if_unstarted(&db, &work).unwrap();
    assert_eq!(snapshot(&db, &work).unwrap()["publishing"], true);
    db.execute(
        "UPDATE landing_checks SET snapshot='{\"publishing\":true}' WHERE report=?1",
        [&work.report],
    )
    .unwrap();
    yield_if_unstarted(&db, &work).unwrap();
    assert_eq!(snapshot(&db, &work).unwrap()["publishing"], true);
}

#[test]
fn report_base_binding_survives_a_reopened_database() {
    let (dir, db) = open();
    let work = deliver(&db, &["first"])[0].1.clone();
    let base = "a".repeat(40);
    let head = "b".repeat(40);
    claim(&db, &work).unwrap();
    bind(&db, &work, &base, &head).unwrap();
    drop(db);
    let db = Connection::open(dir.path().join("journal.sqlite3")).unwrap();
    yield_lane(&db, &work).unwrap();
    claim(&db, &work).unwrap();
    assert!(bind(&db, &work, &base, &"c".repeat(40)).is_err());
    bind(&db, &work, &base, &head).unwrap();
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
    // Exercise both sides of claim_between_waiters_and_arrivals across real reopens.
    // Deliver C and D, then stop the journal so only persisted turns break ties.
    let (dir, mut db) = open();
    let mut waiting = deliver(&db, &["A", "B"]);
    let mut arrivals = ["C", "D"].into_iter();
    for expected in ["A", "B", "A", "C", "B", "D", "A", "C"] {
        let mut items = waiting.clone();
        items.reverse();
        select(&db, &mut items, false, ordinary).unwrap();
        let [(_, chosen)] = items.as_slice() else {
            panic!("expected one publisher")
        };
        assert_eq!(chosen.report, format!("{expected}-report"));
        // A ready report fails final validation before any merge request is sent.
        let ready = json!({"ready":true});
        record(&db, chosen, &json!({"check":ready})).unwrap();
        reserve(&db, chosen, &ready).unwrap();
        record(
            &db,
            chosen,
            &json!({"terminal_hold":true,"hold_reason":"not mergeable"}),
        )
        .unwrap();
        drop(db);
        db = Connection::open(dir.path().join("journal.sqlite3")).unwrap();
        if let Some(name) = arrivals.next() {
            waiting.extend(deliver(&db, &[name]));
        }
        recover(&db, &waiting, false, false).unwrap();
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

/// Exercise the SQLite boundary of serialEarlier and parked_never_selected.
#[test]
fn five_report_ordering_experiment_counts_publications_and_wait() {
    let (_dir, db) = open();
    let reports = deliver(&db, &["first", "second", "third", "fourth", "fifth"]);
    for (i, (_, expected)) in reports.iter().enumerate() {
        let mut items = reports[i..].to_vec();
        items.reverse();
        select(&db, &mut items, false, ordinary).unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].1.report, expected.report);
        assert_eq!(snapshot(&db, expected).unwrap()["publishing"], true);
        record(&db, expected, &json!({"action":"done"})).unwrap();
    }

    let mut items = reports.clone();
    for (_, work) in &reports[..2] {
        record(&db, work, &json!({"check":{"ready":false}})).unwrap();
    }
    select(&db, &mut items, false, |w, check| {
        if check["ready"] == false {
            Priority::Parked(None)
        } else {
            ordinary(w, check)
        }
    })
    .unwrap();
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].1.report, "third-report");
    record(&db, &reports[3].1, &json!({"check":{"ready":true}})).unwrap();
    record(&db, &items[0].1, &json!({"action":"done"})).unwrap();
    assert!(snapshot(&db, &reports[3].1).unwrap().is_null());
    assert_eq!(snapshot(&db, &reports[0].1).unwrap()["ready"], false);
}

fn status(clear: bool, needs_main: bool, reviewed: bool, base: Base) -> Status {
    Status {
        clear,
        approved: clear,
        open_offer: false,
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
            assert_eq!(saved, json!({"publishing":true,"claim_version":1}));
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

#[test]
fn probe_completed_review_wait_allows_another_report() {
    let (_dir, db) = open();
    let mut initial = deliver(&db, &["first", "second"]);
    select(&db, &mut initial, false, ordinary).unwrap();
    let first = initial.remove(0).1;
    record(
        &db,
        &first,
        &json!({"action":"wait","flight":true,"review_request":"complete review awaits main"}),
    )
    .unwrap();
    let mut next = queue(&["first", "second"]);
    select(&db, &mut next, false, ordinary).unwrap();
    assert_eq!(next[0].1.report, "first-report");
    yield_lane(&db, &first).unwrap();
    let (mut view, mut check) = manual::tests::parked_choice(false);
    view["comments"] = json!([]);
    check["review_wait"] = json!(true);
    let work = Work {
        task: "task".into(),
        report: "report".into(),
        commit: "a".repeat(40),
    };
    db.execute("INSERT INTO journal(key) VALUES('report')", [])
        .unwrap();
    claim(&db, &work).unwrap();
    bind(
        &db,
        &work,
        check["base"].as_str().unwrap(),
        check["head"].as_str().unwrap(),
    )
    .unwrap();
    confirm(
        &db,
        &work,
        check["base"].as_str().unwrap(),
        check["head"].as_str().unwrap(),
    )
    .unwrap();
    record(
        &db,
        &work,
        &json!({"check":check,"observed_publication":{"head":check["head"],"base":check["base"]}}),
    )
    .unwrap();
    let pass = Pass::default();
    pass.main
        .set(Ok(check["base"].as_str().unwrap().into()))
        .unwrap();
    pass.view.set(Ok(view)).unwrap();
    let mut items = queue(&["second"]);
    items.push((String::new(), work));
    select(&db, &mut items, false, |w, c| {
        pass.priority(Some(&db), _dir.path(), "main", w, c).unwrap()
    })
    .unwrap();
    assert_eq!(items[0].1.report, "second-report");
}

#[test]
fn neither_a_missing_candidate_nor_a_generic_outcome_releases_a_possible_effect() {
    let (dir, db) = open();
    let work = deliver(&db, &["first", "second", "third"])[0].1.clone();
    claim(&db, &work).unwrap();
    bind(&db, &work, &"a".repeat(40), &"b".repeat(40)).unwrap();
    drop(db);
    let db = Connection::open(dir.path().join("journal.sqlite3")).unwrap();
    for legacy in [false, true] {
        if legacy {
            db.execute(
                "UPDATE landing_checks SET snapshot=?1",
                [json!({"publishing":true,"ready":false}).to_string()],
            )
            .unwrap();
        }
        let before = snapshot(&db, &work).unwrap();
        assert!(stale_unresolved(&db, &work).unwrap());
        let mut other = queue(&["second"]);
        let holds = select(&db, &mut other, false, ordinary).unwrap();
        assert!(other.is_empty() && holds[0].contains("first-report"));
        // It costs its own lane only.
        let mut other = queue(&["second", "third"]);
        super::select(&db, &mut other, false, false, ordinary).unwrap();
        assert_eq!(other.len(), 1);
        yield_lane(&db, &other[0].1).unwrap();
        for outcome in [
            json!({"terminal_hold":true}),
            json!({"action":"retry"}),
            json!({"check":{"ready":false}}),
            json!({"action":"retry","ci":"pending","observed_publication":before["binding"]}),
            json!({"terminal_hold":true,"observed_publication":{"head":"other","base":"different"}}),
        ] {
            assert!(record(&db, &work, &outcome).is_err());
            assert_eq!(snapshot(&db, &work).unwrap(), before);
        }
        let mut candidates = queue(&["first", "second"]);
        select(&db, &mut candidates, false, |_, _| Priority::Parked(None)).unwrap();
        assert_eq!(candidates[0].1.report, work.report);
        assert_eq!(snapshot(&db, &work).unwrap(), before);
    }
}

#[test]
fn two_lanes_are_filled_resumed_and_outlive_each_others_end() {
    let (dir, db) = open();
    let reports = deliver(&db, &["first", "second", "third"]);
    let pick = |db: &Connection| -> Vec<String> {
        let mut items = reports.clone();
        super::select(db, &mut items, false, false, ordinary).unwrap();
        items.into_iter().map(|(_, work)| work.report).collect()
    };
    assert_eq!(pick(&db), ["first-report", "second-report"]);
    let identity = json!({"base":"a".repeat(40),"head":"b".repeat(40)});
    for (_, work) in &reports[..2] {
        bind(&db, work, &"a".repeat(40), &"b".repeat(40)).unwrap();
    }
    drop(db);
    let db = Connection::open(dir.path().join("journal.sqlite3")).unwrap();
    assert_eq!(pick(&db), ["first-report", "second-report"]);
    // A failure frees only its own lane.
    let failed = json!({"action":"retry","observed_publication":identity});
    record(&db, &reports[0].1, &failed).unwrap();
    db.execute("DELETE FROM landing_checks WHERE report='first-report'", [])
        .unwrap();
    let mut items = reports[1..].to_vec();
    super::select(&db, &mut items, false, false, ordinary).unwrap();
    assert_eq!(items.len(), 2);
    // Both pass. The merge of one leaves the other bound to its old base and no longer ready.
    let ready =
        json!({"check":{"ready":true,"head":"b","base":"a"},"observed_publication":identity});
    record(&db, &reports[1].1, &ready).unwrap();
    assert!(!reserve(&db, &reports[1].1, &json!({"ready":true})).unwrap());
    record(&db, &reports[2].1, &json!({"check":{"ready":true}})).unwrap();
    record(&db, &reports[2].1, &json!({"action":"done"})).unwrap();
    let left = snapshot(&db, &reports[1].1).unwrap();
    assert_eq!(left["binding"], identity);
    assert_eq!(left["publishing"], true);
    assert!(left["ready"].is_null() && left["head"].is_null());
    // Lowering the limit drains the lanes without dropping one.
    db.execute("DELETE FROM landing_install_fence", []).unwrap();
    let mut items = reports.clone();
    select(&db, &mut items, false, ordinary).unwrap();
    assert_eq!(items.len(), 1);
}

#[test]
fn stale_decisions_reenter_one_at_a_time_across_both_lanes() {
    let (_dir, db) = open();
    let reports = deliver(&db, &["first", "second", "fresh"]);
    let rank = |work: &Work, _: &Value| match work.report.as_str() {
        "fresh-report" => Priority::Eligible(0),
        _ => Priority::Reentry,
    };
    for _ in 0..2 {
        let mut items = reports.clone();
        super::select(&db, &mut items, false, false, rank).unwrap();
        let chosen: Vec<_> = items.iter().map(|(_, w)| w.report.as_str()).collect();
        assert_eq!(chosen, ["first-report", "fresh-report"]);
    }
    record(&db, &reports[2].1, &json!({"terminal_hold":true})).unwrap();
    let mut items = reports[..2].to_vec();
    super::select(&db, &mut items, false, false, rank).unwrap();
    assert_eq!(items.len(), 1, "the first re-entry is still being checked");
    // It counts as awaiting main's choice, so the survey refuses another one too.
    let (view, _) = manual::tests::parked_choice(false);
    let work = Work {
        task: "task".into(),
        report: "report".into(),
        commit: "a".repeat(40),
    };
    let pass = Pass::default();
    pass.survey(vec![(work, json!({"publishing":true,"reentry":true}))]);
    assert!(other_awaiting(pass.awaiting(&view), "second-report"));
}
