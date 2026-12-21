use super::tests::{deliver, open, ordinary};
use super::*;
use serde_json::json;

#[test]
fn two_lanes_are_filled_resumed_and_outlive_each_others_end() {
    let (dir, db) = open();
    let reports = deliver(&db, &["first", "second", "third"]);
    let pick = |db: &Connection| -> Vec<String> {
        let mut items = reports.clone();
        select(db, &mut items, false, false, ordinary).unwrap();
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
    select(&db, &mut items, false, false, ordinary).unwrap();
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
    select(&db, &mut items, false, true, ordinary).unwrap();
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
        select(&db, &mut items, false, false, rank).unwrap();
        let chosen: Vec<_> = items.iter().map(|(_, w)| w.report.as_str()).collect();
        assert_eq!(chosen, ["first-report", "fresh-report"]);
    }
    record(&db, &reports[2].1, &json!({"terminal_hold":true})).unwrap();
    let mut items = reports[..2].to_vec();
    select(&db, &mut items, false, false, rank).unwrap();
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
