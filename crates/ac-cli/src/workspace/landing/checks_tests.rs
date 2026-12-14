use super::*;
use serde_json::json;
use std::collections::HashMap;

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

fn open() -> (tempfile::TempDir, Connection) {
    let dir = tempfile::tempdir().unwrap();
    let db = Connection::open(dir.path().join("journal.sqlite3")).unwrap();
    db.execute_batch(
            "CREATE TABLE landing_progress(task TEXT PRIMARY KEY, report TEXT NOT NULL, status TEXT NOT NULL, attempts INTEGER NOT NULL DEFAULT 0);
             CREATE TABLE landing_install_fence(task TEXT PRIMARY KEY, report TEXT NOT NULL, merged_commit TEXT NOT NULL);",
        )
        .unwrap();
    prepare(&db).unwrap();
    (dir, db)
}

#[test]
fn a_recorded_publication_resumes_and_the_fence_owner_keeps_the_lane() {
    let (_dir, db) = open();
    let ready = json!({"ready":true});
    let mut items = queue(&["first", "second", "third"]);
    select(&db, &mut items, false, |_, _| false).unwrap();
    assert_eq!(items.len(), 1, "one publication lane");
    assert_eq!(items[0].1.report, "first-report");
    assert_eq!(snapshot(&db, &items[0].1).unwrap()["publishing"], true);
    // A restart or another pass resumes the recorded holder before anything else.
    let mut items = queue(&["first", "second", "third"]);
    record(&db, &items[1].1, &json!({"check":ready})).unwrap();
    select(&db, &mut items, false, |_, _| false).unwrap();
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].1.report, "first-report");
    // The holder reaching final validation keeps the lane through the reservation.
    let holder = items.remove(0).1;
    record(&db, &holder, &json!({"check":ready})).unwrap();
    assert_eq!(snapshot(&db, &holder).unwrap()["publishing"], true);
    assert!(!reserve(&db, &holder, &ready).unwrap());
    let mut items = queue(&["first", "second", "third"]);
    select(&db, &mut items, false, |_, _| false).unwrap();
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].1.report, holder.report);
    assert!(reserve(&db, &holder, &ready).unwrap());
    assert!(reserve(&db, &queue(&["second"])[0].1, &ready).is_err());
    // An owner that is no longer a candidate is reconciled, not silently dropped.
    assert!(select(&db, &mut queue(&["second"]), true, |_, _| false).is_err());
}

#[test]
fn unreadable_candidate_is_reported_and_skipped_without_erasing_its_check() {
    let (_dir, db) = open();
    let mut items = queue(&["broken", "healthy", "scalar"]);
    db.execute_batch(
        "INSERT INTO landing_checks VALUES('broken-report','{'),('scalar-report','42')",
    )
    .unwrap();
    let holds = select(&db, &mut items, false, |_, _| false).unwrap();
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
    assert!(select(&db, &mut items, true, |_, _| false).is_err());
    assert!(reserve(&db, &owner, &json!({"ready":true})).unwrap());
    assert!(snapshot(&db, &queue(&["healthy"])[0].1).unwrap().is_null());
}

#[test]
fn a_parked_head_yields_the_lane_and_the_next_report_takes_it() {
    let (_dir, db) = open();
    let parked =
        |work: &Work, check: &Value| check["ready"] == false && work.report == "first-report";
    record(
        &db,
        &queue(&["first"])[0].1,
        &json!({"check":{"ready":false,"head":"b".repeat(40)}}),
    )
    .unwrap();
    assert!(snapshot(&db, &queue(&["first"])[0].1).unwrap()["publishing"].is_null());
    let mut items = queue(&["first", "second", "third"]);
    select(&db, &mut items, false, parked).unwrap();
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].1.report, "second-report");
    assert_eq!(snapshot(&db, &items[0].1).unwrap()["publishing"], true);
    assert!(snapshot(&db, &queue(&["first"])[0].1).unwrap()["publishing"].is_null());
}

#[test]
fn attempts_rotate_a_report_that_cannot_progress() {
    let (_dir, db) = open();
    let no_hold = |_: &Work, _: &Value| false;
    let mut order = Vec::new();
    for _ in 0..6 {
        let mut items = queue(&["first", "second", "third"]);
        select(&db, &mut items, false, no_hold).unwrap();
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
        recover(&db, &queue(&["first", "second", "third"]), false, false).unwrap();
    }
    assert_eq!(
        order,
        [
            "first-report",
            "second-report",
            "third-report",
            "first-report",
            "second-report",
            "third-report"
        ]
    );
}

#[test]
fn a_new_report_restarts_the_task_attempt_count() {
    let (_dir, db) = open();
    let no_hold = |_: &Work, _: &Value| false;
    let first = queue(&["first"])[0].1.clone();
    for _ in 0..2 {
        let mut items = vec![(String::new(), first.clone())];
        select(&db, &mut items, false, no_hold).unwrap();
        yield_lane(&db, &items[0].1).unwrap();
    }
    let attempts = |report: &str| -> i64 {
        db.query_row(
            "SELECT attempts FROM landing_progress WHERE report=?1",
            [report],
            |row| row.get(0),
        )
        .unwrap()
    };
    assert_eq!(attempts("first-report"), 2);
    let next = Work {
        task: "first-task".into(),
        report: "second-report".into(),
        commit: "a".repeat(40),
    };
    let mut items = vec![(String::new(), next)];
    select(&db, &mut items, false, no_hold).unwrap();
    assert_eq!(attempts("second-report"), 1);
}

/// Five reports on one base, merged one at a time. The queue before this change published
/// every active report on whatever base was current; the lane publishes each report once.
#[test]
fn five_report_ordering_experiment_counts_publications_and_wait() {
    // Exercise the database selection with five reports and a moving base.
    let (_dir, db) = open();
    let names = ["first", "second", "third", "fourth", "fifth"];
    let no_hold = |_: &Work, _: &Value| false;
    let mut remaining = queue(&names);
    let mut publications = Vec::new();
    while !remaining.is_empty() {
        let base = publications.len();
        let mut items = remaining.clone();
        select(&db, &mut items, false, no_hold).unwrap();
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
        check["ready"] == false && matches!(work.report.as_str(), "first-report" | "second-report")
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

/// The incident: four undecided reports parked on one base and main moved past it. The queue
/// before this change published nothing more and merged nothing. Now each re-enters once, one
/// awaiting main's choice at a time; re-entering all of them on each base costs more.
#[test]
fn moved_base_experiment_counts_republications_per_merge() {
    let names = ["first", "second", "third", "fourth"];
    let run = |bounded: bool, rule: &dyn Fn(&Status, bool) -> bool| {
        let (_dir, db) = open();
        let mut main = 1;
        let mut bases: HashMap<String, (u64, bool)> = names
            .iter()
            .map(|n| (format!("{n}-report"), (0, false)))
            .collect();
        for (_, work) in queue(&names) {
            record(&db, &work, &json!({"check":{"ready":false}})).unwrap();
        }
        let (mut published, mut merged) = (0, 0);
        for _ in 0..40 {
            let mut remaining = queue(&names);
            remaining.retain(|(_, w)| bases.contains_key(&w.report));
            if remaining.is_empty() {
                break;
            }
            let of = |w: &Work| {
                let (base, approved) = bases[&w.report];
                let at = if base == main {
                    Base::Current
                } else {
                    Base::Moved
                };
                status(approved && base == main, !approved, true, at)
            };
            let awaiting = awaiting_of(
                remaining
                    .iter()
                    .map(|(_, w)| (&w.report, Ok::<_, ()>(Some(of(w))))),
            );
            let bound = if bounded { &awaiting[..] } else { &[] };
            let mut items = remaining.clone();
            select(&db, &mut items, false, |w, check| {
                check["ready"] == false && rule(&of(w), other_awaiting(Some(bound), &w.report))
            })
            .unwrap();
            if bounded && !awaiting.is_empty() {
                // One report awaits main on this base: no stale report re-enters beside it.
                assert!(items.iter().all(|(_, w)| bases[&w.report].0 == main));
            }
            let Some((_, chosen)) = items.pop() else {
                // Main chooses for the integration awaiting on the current base.
                let Some(report) = awaiting.first() else {
                    break;
                };
                bases.get_mut(report).unwrap().1 = true;
                record(
                    &db,
                    &queue(&[report.trim_end_matches("-report")])[0].1,
                    &json!({"check":{"ready":true}}),
                )
                .unwrap();
                continue;
            };
            let (base, approved) = bases[&chosen.report];
            if approved && base == main {
                record(&db, &chosen, &json!({"action":"done"})).unwrap();
                bases.remove(&chosen.report);
                main += 1;
                merged += 1;
            } else {
                // A new integration on the current base; no earlier approval applies to it.
                assert_eq!(snapshot(&db, &chosen).unwrap(), json!({"publishing":true}));
                published += 1;
                bases.insert(chosen.report.clone(), (main, false));
                record(&db, &chosen, &json!({"check":{"ready":false}})).unwrap();
            }
        }
        (published, merged)
    };
    let before = run(true, &|s: &Status, _| !s.clear);
    let after = run(true, &|s: &Status, other| s.parked(other));
    let unbounded = run(false, &|s: &Status, other| s.parked(other));
    println!("republications, merges: before {before:?} after {after:?} unbounded {unbounded:?}");
    assert_eq!(before, (0, 0), "stale waits never end");
    assert_eq!(after, (4, 4), "one republication per merge");
    assert!(
        unbounded.0 > after.0,
        "re-entering every stale report: {unbounded:?}"
    );
    assert_eq!(unbounded.1, 4);
}
