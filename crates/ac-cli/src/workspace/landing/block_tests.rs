use super::*;
use rusqlite::Connection;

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
    assert_eq!(saved, "{\"blocked\":\"could not resolve commit\"}");
}
