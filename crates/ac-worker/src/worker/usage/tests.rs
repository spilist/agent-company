use super::*;

mod accounts;

#[test]
fn stored_roles_restart_with_their_cursors() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let old = storage::database(&dir.path().join("usage.sqlite3"))?;
    old.execute_batch(
        "CREATE TABLE sources(source TEXT PRIMARY KEY, cli TEXT, role TEXT, cursor TEXT);
         CREATE TABLE events(source TEXT, event TEXT, at INTEGER, provider TEXT, model TEXT, input INTEGER,
           read INTEGER, write INTEGER, output INTEGER, noncached INTEGER, PRIMARY KEY(source,event));
         INSERT INTO sources VALUES('s','claude','main','{\"offset\":99}');
         INSERT INTO events VALUES('s','e',1,'p','m',1,0,0,1,1);",
    )?;
    drop(old);
    let db = database(dir.path())?;
    let left: (i64, i64) = db.query_row(
        "SELECT (SELECT count(*) FROM sources),(SELECT count(*) FROM events)",
        [],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    assert_eq!(left, (0, 0));
    db.execute("INSERT INTO sources VALUES('s','claude',NULL)", [])?;
    drop(db);
    let count: i64 =
        database(dir.path())?.query_row("SELECT count(*) FROM sources", [], |r| r.get(0))?;
    assert_eq!(count, 1, "a current store is kept");
    Ok(())
}

fn init_journal(root: &Path) -> Result<()> {
    let journal = Connection::open(root.join("journal.sqlite3"))?;
    journal.execute_batch(
        "CREATE TABLE workspace_sessions(id TEXT PRIMARY KEY, document TEXT);
         CREATE TABLE workspace_requests(sequence INTEGER PRIMARY KEY, key TEXT, request TEXT, receipt TEXT);
         CREATE TABLE workspace_grants(id TEXT PRIMARY KEY, session TEXT, document TEXT, revoked_at TEXT);
         CREATE TABLE workspace_comments(id TEXT PRIMARY KEY, thread TEXT, actor TEXT, digest TEXT, body TEXT, source TEXT);
         CREATE TABLE workspace_threads(id TEXT PRIMARY KEY, session TEXT, route_role TEXT, generation INTEGER);
         CREATE TABLE workspace_amendments(sequence INTEGER PRIMARY KEY, comment TEXT, digest TEXT, body TEXT, recorded_at TEXT);
         CREATE TABLE tasks(id TEXT PRIMARY KEY, document TEXT);
         CREATE TABLE workspace_report_gates(report TEXT, status TEXT);
         CREATE TABLE workspace_main_history(session TEXT);",
    )?;
    Ok(())
}

#[test]
fn wal_mode_and_samples_index_keep_panel_account_numbers_populated_under_exclusive_writer()
-> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path().join("root");
    std::fs::create_dir_all(&root)?;
    let now = this_machine::now_ms();
    let reset = now / 1000 + 3600;
    let snapshot = json!({"accounts":[
        {"provider":"codex","id":"private-one","updated_at":now - 1000,"windows":[{"label":"7d","remaining":50,"resets_at":reset}]}
    ]});
    sample(&root, &snapshot, now)?;

    let db = database(&root)?;
    let mode: String = db.query_row("PRAGMA journal_mode", [], |r| r.get(0))?;
    assert_eq!(mode.to_lowercase(), "wal");
    let limit: i64 = db.query_row("PRAGMA journal_size_limit", [], |r| r.get(0))?;
    assert_eq!(limit, 16_777_216);
    let pages: i64 = db.query_row("PRAGMA max_page_count", [], |r| r.get(0))?;
    assert_eq!(pages, 32_768);
    let indexes: Vec<String> = db
        .prepare("SELECT name FROM sqlite_master WHERE type='index' AND name IN ('idx_events_at','idx_samples_at') ORDER BY name")?
        .query_map([], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    assert_eq!(indexes, vec!["idx_samples_at"]);

    let tx = rusqlite::Transaction::new_unchecked(&db, rusqlite::TransactionBehavior::Exclusive)?;
    tx.execute(
        "INSERT INTO accounts(provider,account) VALUES('claude','uncommitted')",
        [],
    )?;
    let locked_panel = crate::worker::machines::limits::panel(&root, &snapshot);
    assert_eq!(locked_panel["accounts"][0]["number"], json!(1));
    tx.rollback()?;
    Ok(())
}

#[test]
fn pre_pr7_rollback_db_upgrade_falls_back_to_refresh_blocked_under_external_writer() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path().join("root");
    let home = dir.path().join("home");
    std::fs::create_dir_all(&root)?;
    std::fs::create_dir_all(&home)?;
    init_journal(&root)?;

    let now = this_machine::now_ms();
    let sample_at = now - 60_000;
    let reset = now + 3_600_000;
    let pre = storage::database(&root.join("usage.sqlite3"))?;
    let mode: String = pre.query_row("PRAGMA journal_mode = DELETE", [], |r| r.get(0))?;
    assert_eq!(mode.to_lowercase(), "delete");
    pre.execute_batch(
        "PRAGMA user_version = 1;
         CREATE TABLE accounts(number INTEGER PRIMARY KEY, provider TEXT, account TEXT, UNIQUE(provider,account));
         CREATE TABLE samples(provider TEXT, account TEXT, at INTEGER, reset INTEGER, used REAL, PRIMARY KEY(provider,account,at));
         CREATE TABLE sources(source TEXT PRIMARY KEY, cli TEXT, cursor TEXT);
         CREATE TABLE events(source TEXT REFERENCES sources(source), event TEXT, at INTEGER, provider TEXT, model TEXT, input INTEGER, read INTEGER, write INTEGER, output INTEGER, noncached INTEGER, PRIMARY KEY(source,event));",
    )?;
    pre.execute(
        "INSERT INTO accounts(number,provider,account) VALUES(1,'codex','acct')",
        [],
    )?;
    pre.execute(
        "INSERT INTO samples VALUES('codex','acct',?,?,48.0)",
        params![sample_at as i64, reset as i64],
    )?;

    pre.execute_batch("BEGIN IMMEDIATE")?;
    let installs = |_db: &Connection| Ok(outcomes::Installed::new());
    let blocked = report(&root, &home, 1, None, installs)?;
    assert_eq!(blocked["refreshBlocked"], json!(true));
    assert_eq!(blocked["weekly"][0]["used"], json!(48.0));
    pre.execute_batch("ROLLBACK")?;
    drop(pre);

    let upgraded = report(&root, &home, 1, None, installs)?;
    assert_eq!(upgraded["refreshBlocked"], json!(false));
    assert_eq!(upgraded["weekly"][0]["used"], json!(48.0));
    let check = storage::database(&root.join("usage.sqlite3"))?;
    let mode: String = check.query_row("PRAGMA journal_mode", [], |r| r.get(0))?;
    assert_eq!(mode.to_lowercase(), "wal");
    let has_index: i64 = check.query_row(
        "SELECT count(*) FROM sqlite_master WHERE type='index' AND name='idx_samples_at'",
        [],
        |r| r.get(0),
    )?;
    assert_eq!(has_index, 1);
    Ok(())
}

#[test]
fn report_releases_mutex_before_outcomes_read() -> Result<()> {
    use std::sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    };
    use std::time::Duration;

    const WATCHDOG: Duration = Duration::from_secs(5);

    let dir = tempfile::tempdir()?;
    let root = dir.path().join("root");
    let home = dir.path().join("home");
    std::fs::create_dir_all(&root)?;
    std::fs::create_dir_all(&home)?;
    init_journal(&root)?;
    drop(database(&root)?);

    let (entered_tx, entered_rx) = mpsc::channel::<()>();
    let (release_tx, release_rx) = mpsc::channel::<()>();
    let release_rx = Arc::new(Mutex::new(release_rx));
    let first_only = Arc::new(AtomicBool::new(true));
    let _hook = test_hooks::install(&root, move |point| {
        if point == "outcomes::read" && first_only.swap(false, Ordering::SeqCst) {
            let _ = entered_tx.send(());
            release_rx
                .lock()
                .unwrap()
                .recv_timeout(WATCHDOG)
                .expect("outcomes::read release watchdog");
        }
    });

    let (req1_tx, req1_rx) = mpsc::channel::<std::result::Result<Value, String>>();
    let root1 = root.clone();
    let home1 = home.clone();
    let installs = |_db: &Connection| Ok(outcomes::Installed::new());
    let handle = std::thread::spawn(move || {
        let res = report(&root1, &home1, 1, None, installs).map_err(|e| e.to_string());
        let _ = req1_tx.send(res);
    });

    entered_rx
        .recv_timeout(WATCHDOG)
        .expect("request 1 did not reach outcomes::read");

    let second = report(&root, &home, 1, None, installs)?;
    assert_eq!(second["refreshBlocked"], json!(false));
    assert!(
        req1_rx.try_recv().is_err(),
        "request 1 finished before release gate"
    );

    release_tx.send(()).unwrap();
    let first = req1_rx
        .recv_timeout(WATCHDOG)
        .expect("request 1 did not finish after release")
        .unwrap();
    handle.join().unwrap();
    assert_eq!(first["refreshBlocked"], json!(false));
    Ok(())
}

#[cfg(unix)]
#[test]
fn report_marks_chmod_000_pi_log_incomplete_and_recovers_after_restore() -> Result<()> {
    use std::os::unix::fs::PermissionsExt;

    if rustix::process::geteuid().as_raw() == 0 {
        return Ok(());
    }

    let dir = tempfile::tempdir()?;
    let root = dir.path().join("root");
    let home = dir.path().join("home");
    let pi_dir = home.join(".pi/agent/sessions/proj");
    std::fs::create_dir_all(&root)?;
    std::fs::create_dir_all(&pi_dir)?;
    init_journal(&root)?;

    let journal = Connection::open(root.join("journal.sqlite3"))?;
    journal.execute(
        "INSERT INTO workspace_sessions VALUES('ws-pi', '{\"engine\":\"pi\",\"provider_session\":\"pi-report\"}')",
        [],
    )?;
    drop(journal);

    let now_rfc3339 =
        time::OffsetDateTime::from_unix_timestamp((this_machine::now_ms() / 1000) as i64)
            .unwrap()
            .format(&time::format_description::well_known::Rfc3339)
            .unwrap();
    let log_path = pi_dir.join("pi-report.jsonl");
    let header = json!({"type":"session","id":"pi-report"}).to_string();
    let msg = json!({
        "id": "m1",
        "type": "message",
        "timestamp": now_rfc3339,
        "message": {
            "role": "assistant",
            "provider": "opengateway",
            "model": "m1",
            "responseId": "r1",
            "usage": {"input": 10, "cacheRead": 0, "cacheWrite": 0, "output": 5}
        }
    })
    .to_string();
    std::fs::write(&log_path, format!("{header}\n{msg}\n"))?;

    struct Restore(std::path::PathBuf);
    impl Drop for Restore {
        fn drop(&mut self) {
            let _ = std::fs::set_permissions(&self.0, std::fs::Permissions::from_mode(0o644));
        }
    }
    let _guard = Restore(log_path.clone());

    let installs = |_db: &Connection| Ok(outcomes::Installed::new());
    let first = report(&root, &home, 1, None, installs)?;
    assert_eq!(first["coverage"]["pi"], json!([1, 0, 0]));
    assert_eq!(first["tokens"]["complete"], json!(true));
    assert_eq!(first["tokens"]["value"], json!(15));

    std::fs::set_permissions(&log_path, std::fs::Permissions::from_mode(0o000))?;
    let locked = report(&root, &home, 1, None, installs)?;
    assert_eq!(locked["coverage"]["pi"], json!([1, 1, 0]));
    assert_eq!(locked["tokens"]["complete"], json!(false));

    std::fs::set_permissions(&log_path, std::fs::Permissions::from_mode(0o644))?;
    let restored = report(&root, &home, 1, None, installs)?;
    assert_eq!(restored["coverage"]["pi"], json!([1, 0, 0]));
    assert_eq!(restored["tokens"]["complete"], json!(true));
    assert_eq!(restored["tokens"]["value"], json!(15));
    Ok(())
}
