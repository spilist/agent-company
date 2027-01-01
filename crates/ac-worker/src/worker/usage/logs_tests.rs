use super::*;
use crate::worker::usage::database;
use ac_agents::usage::SubagentExpected;

fn store() -> Result<(tempfile::TempDir, Connection)> {
    let dir = tempfile::tempdir()?;
    let db = database(dir.path())?;
    db.execute("INSERT INTO sources VALUES('test','pi',NULL)", [])?;
    Ok((dir, db))
}

fn reader<'a>(db: &'a Connection, cursor: &'a mut Cursor, since: u64) -> Reader<'a> {
    Reader {
        db,
        source: "test",
        since,
        cursor,
    }
}

#[test]
fn a_pi_subagent_result_is_charged_to_a_subagent_of_the_parent_role_at_each_response_time()
-> Result<()> {
    let (_dir, db) = store()?;
    let child = subagent_source("test");
    let mut cursor = Cursor::default();
    let row = |key: &str, input, at| {
        let counts = [Some(input), Some(0), Some(0), Some(2)];
        (key.into(), "model".into(), "provider".into(), counts, at)
    };
    reader(&db, &mut cursor, 0).observe(
        100,
        Record::Messages {
            call: Some("call".into()),
            rows: vec![
                row("own time", 1, Some(90)),
                row("no time", 2, None),
                row("later", 3, Some(110)),
            ],
            gap: false,
            result: None,
        },
    )?;
    let parent = usage::Session {
        work: vec![(50, None)],
        ..Default::default()
    };
    let started = usage::Session {
        child: true,
        starter: Some("test".into()),
        ..Default::default()
    };
    let holders = [
        ("test".to_owned(), (parent, true)),
        (child, (started, true)),
    ];
    classify(&db, Holders::from(holders))?;
    let mut stmt = db.prepare(
        "SELECT at,input,usage_role(source,at),usage_owner(source,at) FROM events ORDER BY at",
    )?;
    let rows: Vec<(i64, i64, String, String)> = stmt
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let charged = |at, input| (at, input, "subagent".to_owned(), "worker".to_owned());
    assert_eq!(rows, [charged(90, 1), charged(100, 2), charged(110, 3)]);
    Ok(())
}

#[test]
fn a_parallel_call_stays_open_until_every_agent_has_reported() -> Result<()> {
    let (_dir, db) = store()?;
    let mut cursor = Cursor::default();
    let mut reader = reader(&db, &mut cursor, 0);
    let expected = SubagentExpected {
        mode: "parallel".into(),
        agents: vec!["reviewer".into(), "scout".into()],
    };
    reader.observe(100, Record::SubagentStarted("call".into(), Some(expected)))?;
    for (agents, open) in [(&["reviewer"][..], true), (&["reviewer", "scout"], false)] {
        let result = usage::SubagentResult {
            mode: "parallel".into(),
            agents: agents.iter().map(|agent| Some((*agent).into())).collect(),
            steps: vec![None; agents.len()],
            terminal_failure: false,
        };
        let record = Record::Messages {
            call: Some("call".into()),
            rows: vec![],
            gap: open,
            result: Some(result),
        };
        reader.observe(101, record)?;
        assert_eq!(reader.cursor.open_calls.contains("call"), open);
    }
    assert!(reader.cursor.gaps);
    Ok(())
}

#[test]
fn a_persisted_assistant_call_is_open_until_its_persisted_result() -> Result<()> {
    use std::io::Write;

    let (dir, db) = store()?;
    let path = dir.path().join("session.jsonl");
    std::fs::write(
        &path,
        concat!(
            r#"{"id":"event-assistant","type":"message","timestamp":"2026-12-19T00:00:01Z","message":{"role":"assistant","provider":"opengateway","model":"deepseek/deepseek-v4.1-flash-eco","responseId":"response-assistant","usage":{"input":10,"cacheRead":4,"cacheWrite":2,"output":3},"content":[{"type":"toolCall","id":"call-persisted","name":"subagent","arguments":{"agent":"reviewer","task":"review"}}]}}"#,
            "\n"
        ),
    )?;
    let mut cursor = Cursor::default();
    let mut reader = reader(&db, &mut cursor, 0);
    reader.file(&path, "pi", "session")?;
    assert!(reader.cursor.open_calls.contains("call-persisted"));

    let mut file = std::fs::OpenOptions::new().append(true).open(&path)?;
    writeln!(
        file,
        "{}",
        json!({
            "id": "event-result",
            "type": "message",
            "timestamp": "2026-12-19T00:00:02Z",
            "message": {
                "role": "toolResult",
                "toolName": "subagent",
                "toolCallId": "call-persisted",
                "details": {"mode": "single", "results": [{
                    "agent": "reviewer",
                    "model": "opengateway/deepseek/deepseek-v4.1-flash-eco",
                    "provider": "opengateway",
                    "step": 1,
                    "status": "completed",
                    "usageComplete": true,
                    "usage": {"input": 1, "cacheRead": 0, "cacheWrite": 0, "output": 1, "turns": 1},
                    "usageEvents": [{"id": "response-child", "at": 100, "provider": "opengateway", "model": "deepseek/deepseek-v4.1-flash-eco", "input": 1, "cacheRead": 0, "cacheWrite": 0, "output": 1}]
                }]}
            }
        })
    )?;
    reader.file(&path, "pi", "session")?;
    assert!(reader.cursor.open_calls.is_empty());
    Ok(())
}

#[test]
fn a_cursor_written_before_open_calls_existed_still_deserializes() -> Result<()> {
    let cursor: Cursor = serde_json::from_str(
        r#"{"offset":12,"high":[0,0,0,0],"missing":[false,false,false,false],"model":"m","provider":"p","gaps":false}"#,
    )?;
    assert!(cursor.open_calls.is_empty());
    Ok(())
}

#[test]
fn missing_read_at_period_boundary_cannot_charge_old_input() -> Result<()> {
    let (dir, db) = store()?;
    let mut cursor = Cursor::default();
    let mut reader = reader(&db, &mut cursor, 100);
    reader.cumulative(50, [Some(100), None, None, Some(7)])?;
    reader.cumulative(101, [Some(140), Some(60), None, Some(9)])?;
    let row = db.query_row("SELECT noncached,output FROM events", [], |r| {
        Ok((r.get::<_, Option<i64>>(0)?, r.get::<_, i64>(1)?))
    })?;
    assert_eq!(row, (None, 2));
    reader.since = 102;
    let path = dir.path().join("usage");
    let sample = |timestamp: &str, output| json!({"timestamp": timestamp, "type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"output_tokens":output}}}});
    let at = "1970-01-01T00:00:00.102Z";
    std::fs::write(
        &path,
        format!(
            "{}\n{}\n{}\n",
            sample("invalid", 15),
            sample(at, 39),
            sample(at, 42)
        ),
    )?;
    let cumulative = |id: &&str| {
        matches!(
            usage::record(id, "test", &sample(at, 1)),
            Ok(Record::Cumulative(_))
        )
    };
    let cli = ac_agents::ids()
        .find(cumulative)
        .ok_or("no cumulative adapter")?;
    reader.file(&path, cli, "test")?;
    let sum: i64 = db.query_row("SELECT sum(output) FROM events WHERE at >= 102", [], |r| {
        r.get(0)
    })?;
    assert_eq!(sum, 3);
    use std::io::Write;
    let mut log = std::fs::OpenOptions::new().append(true).open(&path)?;
    let later = "1970-01-01T00:00:00.103Z";
    let replay = [sample("invalid", 60), sample(at, 42), sample(later, 70)];
    writeln!(log, "{}\n{}\n{}", replay[0], replay[1], replay[2])?;
    reader.file(&path, cli, "test")?;
    let sum: i64 = db.query_row("SELECT sum(output) FROM events WHERE at >= 102", [], |r| {
        r.get(0)
    })?;
    assert_eq!(sum, 3);
    Ok(())
}

#[test]
fn unchanged_jsonl_files_skip_source_writes_while_appends_and_pending_tails_re_read() -> Result<()>
{
    use std::io::Write;

    let dir = tempfile::tempdir()?;
    let root = dir.path().join("root");
    let home = dir.path().join("home");
    let pi_dir = home.join(".pi/agent/sessions/proj");
    std::fs::create_dir_all(&root)?;
    std::fs::create_dir_all(&pi_dir)?;

    let journal = Connection::open(root.join("journal.sqlite3"))?;
    journal.execute_batch(
        "CREATE TABLE workspace_sessions(id TEXT PRIMARY KEY, document TEXT);
         CREATE TABLE workspace_requests(sequence INTEGER PRIMARY KEY, key TEXT, request TEXT, receipt TEXT);
         CREATE TABLE workspace_grants(id TEXT PRIMARY KEY, session TEXT, document TEXT, revoked_at TEXT);
         CREATE TABLE workspace_comments(id TEXT PRIMARY KEY, thread TEXT, actor TEXT, digest TEXT, body TEXT, source TEXT);
         CREATE TABLE workspace_threads(id TEXT PRIMARY KEY, session TEXT, route_role TEXT, generation INTEGER);
         CREATE TABLE workspace_amendments(sequence INTEGER PRIMARY KEY, comment TEXT, digest TEXT, body TEXT, recorded_at TEXT);
         INSERT INTO workspace_sessions VALUES('ws-1', '{\"engine\":\"pi\",\"provider_session\":\"sess-1\"}');",
    )?;
    drop(journal);

    let msg = |id: &str, resp: &str, input: u64| {
        json!({
            "id": id,
            "type": "message",
            "timestamp": "2026-12-28T00:00:01Z",
            "message": {
                "role": "assistant",
                "provider": "opengateway",
                "model": "m1",
                "responseId": resp,
                "usage": {"input": input, "cacheRead": 0, "cacheWrite": 0, "output": 5}
            }
        })
        .to_string()
    };

    let log_path = pi_dir.join("sess-1.jsonl");
    let header = json!({"type":"session","id":"sess-1"}).to_string();
    let msg1 = msg("m1", "r1", 10);
    let msg2 = msg("m2", "r2", 20);
    std::fs::write(&log_path, format!("{header}\n{msg1}\n"))?;

    let db = database(&root)?;
    let (cov1, _) = collect(&db, &root, &home, 0, true)?;
    assert_eq!(cov1["pi"], json!([1, 0, 0]));
    let changes_after_first = db.total_changes();
    assert!(changes_after_first > 0);

    let (cov_unchanged, _) = collect(&db, &root, &home, 0, true)?;
    assert_eq!(cov_unchanged["pi"], json!([1, 0, 0]));
    assert_eq!(db.total_changes(), changes_after_first);

    let split = msg2.len() / 2;
    let mut f = std::fs::OpenOptions::new().append(true).open(&log_path)?;
    write!(f, "{}", &msg2[..split])?;
    drop(f);

    let (cov_partial1, _) = collect(&db, &root, &home, 0, true)?;
    assert_eq!(cov_partial1["pi"], json!([1, 0, 1]));
    let changes_after_partial = db.total_changes();
    assert!(changes_after_partial > changes_after_first);

    let (cov_partial2, _) = collect(&db, &root, &home, 0, true)?;
    assert_eq!(cov_partial2["pi"], json!([1, 0, 1]));
    assert!(db.total_changes() > changes_after_partial);

    let mut f = std::fs::OpenOptions::new().append(true).open(&log_path)?;
    writeln!(f, "{}", &msg2[split..])?;
    drop(f);

    let (cov_completed, _) = collect(&db, &root, &home, 0, true)?;
    assert_eq!(cov_completed["pi"], json!([1, 0, 0]));
    let count: i64 = db.query_row("SELECT count(*) FROM events", [], |r| r.get(0))?;
    assert_eq!(count, 2);
    let changes_after_completed = db.total_changes();

    let (cov_completed_again, _) = collect(&db, &root, &home, 0, true)?;
    assert_eq!(cov_completed_again["pi"], json!([1, 0, 0]));
    assert_eq!(db.total_changes(), changes_after_completed);

    let mut f = std::fs::OpenOptions::new().append(true).open(&log_path)?;
    writeln!(f, "not json")?;
    drop(f);
    let (cov_gap, _) = collect(&db, &root, &home, 0, true)?;
    assert_eq!(cov_gap["pi"], json!([1, 0, 1]));
    let changes_after_gap = db.total_changes();

    let (cov_gap_unchanged, _) = collect(&db, &root, &home, 0, true)?;
    assert_eq!(cov_gap_unchanged["pi"], json!([1, 0, 1]));
    assert_eq!(db.total_changes(), changes_after_gap);

    let msg3 = msg("m3", "r3", 30);
    std::fs::write(&log_path, format!("{header}\n{msg3}\n"))?;
    let (cov_trunc, _) = collect(&db, &root, &home, 0, true)?;
    assert_eq!(cov_trunc["pi"], json!([1, 0, 1]));
    let count_after_trunc: i64 = db.query_row("SELECT count(*) FROM events", [], |r| r.get(0))?;
    assert_eq!(count_after_trunc, 3);

    #[cfg(unix)]
    {
        let msg4 = msg("m4", "r4", 40);
        assert_eq!(msg3.len(), msg4.len());
        let orig_meta = std::fs::symlink_metadata(&log_path)?;
        let orig_mtime = orig_meta.modified()?;
        let tmp_path = pi_dir.join("sess-1.tmp");
        std::fs::write(&tmp_path, format!("{header}\n{msg4}\n"))?;
        std::fs::File::options()
            .write(true)
            .open(&tmp_path)?
            .set_modified(orig_mtime)?;
        std::fs::rename(&tmp_path, &log_path)?;
        let new_meta = std::fs::symlink_metadata(&log_path)?;
        assert_eq!(new_meta.len(), orig_meta.len());
        assert_eq!(
            usage::file_mtime_ns(&new_meta),
            usage::file_mtime_ns(&orig_meta)
        );
        assert_ne!(
            usage::file_identity(&new_meta),
            usage::file_identity(&orig_meta)
        );

        let changes_before_replace = db.total_changes();
        let _ = collect(&db, &root, &home, 0, true)?;
        assert!(db.total_changes() > changes_before_replace);
        let count_after_replace: i64 =
            db.query_row("SELECT count(*) FROM events", [], |r| r.get(0))?;
        assert_eq!(count_after_replace, 4);

        let target = home.join("real.jsonl");
        std::fs::rename(&log_path, &target)?;
        std::os::unix::fs::symlink(&target, &log_path)?;
        let (cov_sym, _) = collect(&db, &root, &home, 0, true)?;
        assert_eq!(cov_sym["pi"], json!([1, 1, 0]));
    }
    Ok(())
}

#[cfg(unix)]
#[test]
fn chmod_000_marks_known_sessions_missing_and_restoring_permissions_recovers_without_rewrites()
-> Result<()> {
    use std::os::unix::fs::PermissionsExt;

    if rustix::process::geteuid().as_raw() == 0 {
        return Ok(());
    }

    let dir = tempfile::tempdir()?;
    let root = dir.path().join("root");
    let home = dir.path().join("home");
    let pi_dir = home.join(".pi/agent/sessions/proj");
    let claude_dir = home.join(".claude/projects/proj");
    std::fs::create_dir_all(&root)?;
    std::fs::create_dir_all(&pi_dir)?;
    std::fs::create_dir_all(&claude_dir)?;

    let journal = Connection::open(root.join("journal.sqlite3"))?;
    journal.execute_batch(
        "CREATE TABLE workspace_sessions(id TEXT PRIMARY KEY, document TEXT);
         CREATE TABLE workspace_requests(sequence INTEGER PRIMARY KEY, key TEXT, request TEXT, receipt TEXT);
         CREATE TABLE workspace_grants(id TEXT PRIMARY KEY, session TEXT, document TEXT, revoked_at TEXT);
         CREATE TABLE workspace_comments(id TEXT PRIMARY KEY, thread TEXT, actor TEXT, digest TEXT, body TEXT, source TEXT);
         CREATE TABLE workspace_threads(id TEXT PRIMARY KEY, session TEXT, route_role TEXT, generation INTEGER);
         CREATE TABLE workspace_amendments(sequence INTEGER PRIMARY KEY, comment TEXT, digest TEXT, body TEXT, recorded_at TEXT);
         INSERT INTO workspace_sessions VALUES('ws-pi', '{\"engine\":\"pi\",\"provider_session\":\"pi-perm\"}');
         INSERT INTO workspace_sessions VALUES('ws-claude', '{\"engine\":\"claude\",\"provider_session\":\"claude-perm\"}');",
    )?;
    drop(journal);

    let pi_path = pi_dir.join("pi-perm.jsonl");
    let pi_header = json!({"type":"session","id":"pi-perm"}).to_string();
    let pi_msg = json!({
        "id": "m1",
        "type": "message",
        "timestamp": "2026-12-28T00:00:01Z",
        "message": {
            "role": "assistant",
            "provider": "opengateway",
            "model": "m1",
            "responseId": "r1",
            "usage": {"input": 10, "cacheRead": 0, "cacheWrite": 0, "output": 5}
        }
    })
    .to_string();
    std::fs::write(&pi_path, format!("{pi_header}\n{pi_msg}\n"))?;

    let claude_path = claude_dir.join("claude-perm.jsonl");
    let claude_msg = json!({
        "type": "assistant",
        "sessionId": "claude-perm",
        "requestId": "req-1",
        "timestamp": "2026-12-28T00:00:01Z",
        "message": {
            "id": "msg-1",
            "model": "claude-sonnet",
            "usage": {"input_tokens": 12, "cache_read_input_tokens": 0, "cache_creation_input_tokens": 0, "output_tokens": 4}
        }
    })
    .to_string();
    std::fs::write(&claude_path, format!("{claude_msg}\n"))?;

    struct Restore(Vec<std::path::PathBuf>);
    impl Drop for Restore {
        fn drop(&mut self) {
            for p in &self.0 {
                let _ = std::fs::set_permissions(p, std::fs::Permissions::from_mode(0o644));
            }
        }
    }
    let _guard = Restore(vec![pi_path.clone(), claude_path.clone()]);

    let db = database(&root)?;
    let (cov1, _) = collect(&db, &root, &home, 0, true)?;
    assert_eq!(cov1["pi"], json!([1, 0, 0]));
    assert_eq!(cov1["claude"], json!([1, 0, 0]));
    let (tokens1, _) = crate::worker::usage::totals::summarize(&[], &cov1, false);
    assert_eq!(tokens1["complete"], json!(true));
    let changes_after_ingest = db.total_changes();

    let pi_before = usage::FileFingerprint::from_metadata(&std::fs::symlink_metadata(&pi_path)?);
    let claude_before =
        usage::FileFingerprint::from_metadata(&std::fs::symlink_metadata(&claude_path)?);
    std::fs::set_permissions(&pi_path, std::fs::Permissions::from_mode(0o000))?;
    std::fs::set_permissions(&claude_path, std::fs::Permissions::from_mode(0o000))?;
    assert_eq!(
        usage::FileFingerprint::from_metadata(&std::fs::symlink_metadata(&pi_path)?),
        pi_before
    );
    assert_eq!(
        usage::FileFingerprint::from_metadata(&std::fs::symlink_metadata(&claude_path)?),
        claude_before
    );

    let (cov_locked, _) = collect(&db, &root, &home, 0, true)?;
    assert_eq!(cov_locked["pi"], json!([1, 1, 0]));
    assert_eq!(cov_locked["claude"], json!([1, 1, 0]));
    let (tokens_locked, _) = crate::worker::usage::totals::summarize(&[], &cov_locked, false);
    assert_eq!(tokens_locked["complete"], json!(false));

    std::fs::set_permissions(&pi_path, std::fs::Permissions::from_mode(0o644))?;
    std::fs::set_permissions(&claude_path, std::fs::Permissions::from_mode(0o644))?;

    let (cov_restored, _) = collect(&db, &root, &home, 0, true)?;
    assert_eq!(cov_restored["pi"], json!([1, 0, 0]));
    assert_eq!(cov_restored["claude"], json!([1, 0, 0]));
    let (tokens_restored, _) = crate::worker::usage::totals::summarize(&[], &cov_restored, false);
    assert_eq!(tokens_restored["complete"], json!(true));
    assert_eq!(db.total_changes(), changes_after_ingest);

    let (cov_again, _) = collect(&db, &root, &home, 0, true)?;
    assert_eq!(cov_again["pi"], json!([1, 0, 0]));
    assert_eq!(cov_again["claude"], json!([1, 0, 0]));
    assert_eq!(db.total_changes(), changes_after_ingest);
    Ok(())
}
