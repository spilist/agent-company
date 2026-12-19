use super::*;

#[test]
fn late_daily_posts_do_not_move_tomorrows_clock() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let mut db = crate::storage::database(&root.join("journal.sqlite3"))?;
    crate::journal::store::begin(&mut db)?.commit()?;
    let posted = |at: &str| tick_at(root, at).unwrap().is_none();
    assert!(!posted("2026-01-01T01:00:00Z"));
    assert!(!posted("2026-01-01T05:00:00Z"));
    db.execute_batch(
        "INSERT INTO workspace_threads(id,target_key,target,revision,generation)
         VALUES ('discussion','main','{}',1,1);
         INSERT INTO workspace_questions(id,thread,document) VALUES ('q','discussion','{}');
         INSERT INTO workspace_comments(id,thread,actor,body,recorded_at,source,digest)
         VALUES ('answer','discussion','commander','early decision','2026-01-01T02:00:00Z','{}','test');
         INSERT INTO workspace_answers(id,question) VALUES ('answer','q');",
    )?;
    assert!(posted("2026-01-03T05:00:00Z"));
    let first = view(&db)?.latest.unwrap();
    assert_eq!(first.window_start, "2026-01-01T01:00:00Z");
    let body: String = db.query_row(
        "SELECT body FROM workspace_comments WHERE thread=?1",
        [first.thread],
        |row| row.get(0),
    )?;
    assert!(body.contains("early decision"));

    assert!(!posted("2026-01-03T23:59:59Z"));
    assert!(posted("2026-01-04T00:00:00Z"));
    assert!(!posted("2026-01-04T00:00:00Z"));
    for at in ["00:01:00", "04:59:59", "05:00:00"] {
        assert!(!posted(&format!("2026-01-04T{at}Z")));
    }
    assert!(posted("2026-01-05T00:00:00Z"));
    assert!(posted("2026-01-06T00:01:37Z"));
    assert!(posted("2026-01-07T00:00:00Z"));
    store(&db, HOUR_KEY, 14)?;
    assert!(!posted("2026-01-07T05:00:00Z"));
    store(&db, HOUR_KEY, 8)?;
    store(&db, MINUTE_KEY, 30)?;
    assert!(!posted("2026-01-07T23:29:59Z"));
    assert!(posted("2026-01-07T23:30:00Z"));
    assert!(!posted("2026-01-06T05:00:00Z"));

    // A late post one second before KST midnight still belongs to yesterday.
    assert!(posted("2026-01-09T14:59:59Z"));
    assert_eq!(
        view(&db)?.latest.unwrap().window_start,
        "2026-01-07T23:30:00Z"
    );
    // Older controllers could append the comment just across midnight.
    db.execute(
        "UPDATE workspace_retros SET created_at='2026-01-09T15:00:01.000Z'
         WHERE window_end='2026-01-09T14:59:59Z'",
        [],
    )?;
    store(&db, HOUR_KEY, 0)?;
    store(&db, MINUTE_KEY, 0)?;
    let race = || tick_at(root, "2026-01-09T15:00:02Z").unwrap().is_none();
    std::thread::scope(|s| {
        let peer = s.spawn(race);
        assert_ne!(race(), peer.join().unwrap());
    });
    let latest = view(&db)?.latest.unwrap();
    assert_eq!(latest.window_start, "2026-01-09T14:59:59Z");
    assert_eq!(latest.window_end, "2026-01-09T15:00:02Z");

    store(&db, PERIOD_KEY, 2)?;
    assert!(!posted("2026-01-09T17:00:01Z"));
    assert!(posted("2026-01-09T17:00:02Z"));
    store(&db, PERIOD_KEY, 48)?;
    store(&db, HOUR_KEY, 9)?;
    assert!(!posted("2026-01-11T17:00:02Z"));
    assert!(posted("2026-01-12T00:00:00Z"));
    Ok(())
}
