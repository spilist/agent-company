use super::*;

pub(super) fn fixture() -> Result<(tempfile::TempDir, Connection)> {
    let dir = tempfile::tempdir()?;
    let mut db = crate::storage::database(&dir.path().join("journal.sqlite3"))?;
    crate::journal::store::begin(&mut db)?.commit()?;
    db.execute("INSERT INTO workspace_threads(id,target_key,target,revision,generation) VALUES ('discussion','main','{}',1,1)", [])?;
    Ok((dir, db))
}

/// The commander's answer to its own question.
pub(super) fn decide(db: &Connection, id: &str, body: &str, at: &str) -> Result<()> {
    let question = format!("q-{id}");
    db.execute(
        "INSERT INTO workspace_questions(id,thread,document) VALUES (?1,'discussion','{}')",
        [&question],
    )?;
    db.execute("INSERT INTO workspace_comments(id,thread,actor,body,recorded_at,source,digest) VALUES (?1,'discussion','commander',?2,?3,'{}','test')", [id, body, at])?;
    db.execute(
        "INSERT INTO workspace_answers(id,question) VALUES (?1,?2)",
        [id, &question],
    )?;
    Ok(())
}

/// Posts a retro that is due and returns its text.
pub(super) fn retro(root: &Path, db: &Connection, at: &str) -> Result<String> {
    assert!(tick_at(root, at)?.is_none(), "not due at {at}");
    Ok(db.query_row(
        "SELECT body FROM workspace_comments WHERE thread=?1",
        [view(db)?.latest.unwrap().thread],
        |row| row.get(0),
    )?)
}

#[test]
fn late_daily_posts_do_not_move_tomorrows_clock() -> Result<()> {
    let (dir, db) = fixture()?;
    let root = dir.path();
    let posted = |at: &str| tick_at(root, at).unwrap().is_none();
    assert!(!posted("2026-01-01T01:00:00Z"));
    assert!(!posted("2026-01-01T05:00:00Z"));
    decide(&db, "answer", "early decision", "2026-01-01T02:00:00Z")?;
    assert!(retro(root, &db, "2026-01-03T05:00:00Z")?.contains("early decision"));
    let first = view(&db)?.latest.unwrap();
    assert_eq!(first.window_start, "2026-01-01T01:00:00Z");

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

    assert!(posted("2026-01-09T14:59:59Z"));
    assert_eq!(
        view(&db)?.latest.unwrap().window_start,
        "2026-01-07T23:30:00Z"
    );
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

#[test]
fn idle_controller_checks_the_last_minute_before_midnight() -> Result<()> {
    let (dir, db) = fixture()?;
    let root = dir.path();
    store(&db, HOUR_KEY, 23)?;
    store(&db, MINUTE_KEY, 59)?;
    let before = "2026-01-01T14:58:59.990Z";
    let install = tick_at(root, before)?.unwrap();
    let idle = tick_at(root, before)?.unwrap();
    assert!(install.max(idle) <= Duration::from_secs(5));
    let due = "2026-01-01T14:59:05Z";
    db.execute_batch(
        "CREATE TRIGGER refuse_retro BEFORE INSERT ON workspace_retros
         BEGIN SELECT RAISE(ABORT,'write refused'); END;",
    )?;
    assert!(
        tick_at(root, due)
            .unwrap_err()
            .to_string()
            .contains("write refused")
    );
    assert!(view(&db)?.latest.is_none());
    db.execute_batch("DROP TRIGGER refuse_retro")?;
    assert!(tick_at(root, due)?.is_none());
    assert!(tick_at(root, "2026-01-01T15:00:01Z")?.is_some());
    assert!(tick_at(root, "2026-01-02T14:59:00Z")?.is_none());
    assert_eq!(view(&db)?.latest.unwrap().window_start, due);
    Ok(())
}

#[test]
fn large_and_backdated_answers_do_not_stop_later_posts() -> Result<()> {
    let (dir, db) = fixture()?;
    let root = dir.path();
    tick_at(root, "2026-01-01T00:00:00Z")?;
    let large = "x".repeat(33000);
    decide(&db, "old", &large, "2026-01-01T00:00:30Z")?;
    assert!(tick_at(root, "2026-01-02T00:01:37.485Z")?.is_none());
    decide(&db, "a", &large, "2026-01-01T00:00:30Z")?;
    decide(&db, "b", &large[..12_000], "2026-01-02T12:00:00Z")?;
    decide(&db, "c", "backdated decision", "2026-01-01T00:00:30Z")?;
    let body = retro(root, &db, "2026-01-03T00:00:00Z")?;
    let first = view(&db)?.latest.unwrap();
    assert!(body.len() <= 10 * 1024);
    assert!(body.contains("사령관 결정 · 총 3건"));
    assert!(body.contains("backdated decision"));
    assert!(body.contains("2건 생략"));
    assert!(body.contains("ac workspace show") && body.contains("questions[].answer"));
    let reopened = crate::storage::read_database(&root.join("journal.sqlite3"))?;
    let post = json!(super::super::store::comments_for(
        &reopened,
        &[&first.thread]
    )?);
    let ids = &post[0]["retro_omitted"]["answers"];
    assert_eq!(ids, &json!(["a", "b"]));
    let source: String = reopened.query_row(
        "SELECT source FROM workspace_comments WHERE id=?1",
        [post[0]["id"].as_str().unwrap()],
        |r| r.get(0),
    )?;
    assert_eq!(
        post[0]["source"]["snapshot"],
        crate::storage::digest(source.as_bytes())
    );
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&source)?["record"]["retro_omitted"]["answers"],
        *ids
    );
    assert!(tick_at(root, "2026-01-04T00:00:00Z")?.is_none());
    let count: i64 = db.query_row("SELECT count(*) FROM workspace_retros", [], |r| r.get(0))?;
    assert_eq!(count, 3);
    Ok(())
}
