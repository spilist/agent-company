use super::*;
use rusqlite::Connection;

#[test]
fn blocking_releases_the_publication_fence_when_no_merge_is_in_flight() {
    let db = Connection::open_in_memory().unwrap();
    db.execute_batch(
        "CREATE TABLE landing_checks(report TEXT PRIMARY KEY, snapshot TEXT NOT NULL);
         CREATE TABLE landing_install_fence(task TEXT PRIMARY KEY, report TEXT NOT NULL, merged_commit TEXT NOT NULL);",
    )
    .unwrap();
    let work = Work {
        task: "t".into(),
        report: "r".into(),
        commit: "1".repeat(40),
    };
    db.execute(
        "INSERT INTO landing_install_fence VALUES('t','r',?1)",
        [&work.commit],
    )
    .unwrap();
    block(&db, &work, "could not resolve commit").unwrap();
    release_fence(&db, &work).unwrap();
    let left: bool = db
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM landing_install_fence)",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert!(!left);
}

#[test]
fn blocking_a_report_releases_the_lane_and_keeps_its_reason() {
    let db = Connection::open_in_memory().unwrap();
    db.execute_batch(
        "CREATE TABLE landing_checks(report TEXT PRIMARY KEY, snapshot TEXT NOT NULL);",
    )
    .unwrap();
    let work = Work {
        task: "t".into(),
        report: "r".into(),
        commit: "1".repeat(40),
    };
    db.execute(
        "INSERT INTO landing_checks VALUES('r', '{\"publishing\":true}')",
        [],
    )
    .unwrap();
    block(&db, &work, "could not resolve commit").unwrap();
    let saved: String = db
        .query_row(
            "SELECT snapshot FROM landing_checks WHERE report='r'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    let saved: serde_json::Value = serde_json::from_str(&saved).unwrap();
    assert_eq!(saved["blocked"], "could not resolve commit");
    assert!(saved["blocked_until"].as_u64().unwrap() > 0);
    let pass = checks::Pass::default();
    let now = serde_json::json!({"blocked":"reason","blocked_until": u64::MAX});
    let priority = pass
        .priority(None, std::path::Path::new("."), "m", &work, &now)
        .unwrap();
    assert!(matches!(priority, checks::Priority::Parked(None)));
    let expired = serde_json::json!({"blocked":"reason","blocked_until": 1});
    assert!(matches!(
        pass.priority(None, std::path::Path::new("."), "m", &work, &expired)
            .unwrap(),
        checks::Priority::Eligible(_)
    ));
}
