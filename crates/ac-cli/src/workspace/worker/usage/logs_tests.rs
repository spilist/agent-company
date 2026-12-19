use super::*;
use crate::workspace::worker::usage::database;

#[test]
fn an_open_subagent_call_is_cleared_only_by_its_reported_result() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let db = database(dir.path())?;
    db.execute("INSERT INTO sources VALUES('test','cli',NULL)", [])?;
    let mut cursor = Cursor::default();
    let mut reader = Reader {
        db: &db,
        source: "test",
        since: 0,
        cursor: &mut cursor,
    };
    reader.observe(
        100,
        Record::SubagentStarted(
            "call-one".into(),
            Some(SubagentExpected {
                mode: "single".into(),
                agents: vec!["reviewer".into()],
            }),
        ),
    )?;
    assert!(reader.cursor.open_calls.contains("call-one"));
    reader.observe(
        101,
        Record::Messages {
            call: Some("call-one".into()),
            rows: vec![(
                "response".into(),
                "model".into(),
                "provider".into(),
                [Some(1), Some(0), Some(0), Some(1)],
                None,
            )],
            gap: false,
            result: Some(usage::SubagentResult {
                mode: "single".into(),
                agents: vec![Some("reviewer".into())],
                steps: vec![None],
                terminal_failure: false,
            }),
        },
    )?;
    assert!(reader.cursor.open_calls.is_empty());
    Ok(())
}

#[test]
fn a_pi_subagent_result_is_charged_as_a_subagent_of_the_parent_role() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let db = database(dir.path())?;
    let parent = "parent-source";
    let child = subagent_source(parent);
    db.execute("INSERT INTO sources VALUES(?1,'pi',NULL)", [parent])?;
    let mut cursor = Cursor::default();
    let mut reader = Reader {
        db: &db,
        source: parent,
        since: 0,
        cursor: &mut cursor,
    };
    reader.observe(
        100,
        Record::Messages {
            call: Some("call".into()),
            rows: vec![(
                "response".into(),
                "model".into(),
                "provider".into(),
                [Some(1), Some(0), Some(0), Some(2)],
                Some(90),
            )],
            gap: false,
            result: None,
        },
    )?;
    let mut holders = Holders::new();
    holders.insert(
        parent.into(),
        (
            usage::Session {
                work: vec![(50, None)],
                ..Default::default()
            },
            true,
        ),
    );
    holders.insert(
        child.clone(),
        (
            usage::Session {
                child: true,
                starter: Some(parent.into()),
                ..Default::default()
            },
            true,
        ),
    );
    classify(&db, holders)?;
    let role: String = db.query_row("SELECT usage_role(?1,90)", [&child], |r| r.get(0))?;
    let owner: String = db.query_row("SELECT usage_owner(?1,90)", [&child], |r| r.get(0))?;
    assert_eq!((role.as_str(), owner.as_str()), ("subagent", "worker"));
    let count = |source: &str| -> Result<i64> {
        Ok(db.query_row(
            "SELECT count(*) FROM events WHERE source=?1",
            [source],
            |r| r.get(0),
        )?)
    };
    assert_eq!((count(parent)?, count(&child)?), (0, 1));
    Ok(())
}

#[test]
fn an_incomplete_parallel_result_does_not_close_its_call() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let db = database(dir.path())?;
    db.execute("INSERT INTO sources VALUES('test','cli',NULL)", [])?;
    let mut cursor = Cursor::default();
    let mut reader = Reader {
        db: &db,
        source: "test",
        since: 0,
        cursor: &mut cursor,
    };
    reader.observe(
        100,
        Record::SubagentStarted(
            "call-two".into(),
            Some(SubagentExpected {
                mode: "parallel".into(),
                agents: vec!["reviewer".into(), "scout".into()],
            }),
        ),
    )?;
    reader.observe(
        101,
        Record::Messages {
            call: Some("call-two".into()),
            rows: vec![],
            gap: true,
            result: Some(usage::SubagentResult {
                mode: "parallel".into(),
                agents: vec![Some("reviewer".into())],
                steps: vec![None],
                terminal_failure: false,
            }),
        },
    )?;
    assert!(reader.cursor.open_calls.contains("call-two"));
    reader.observe(
        102,
        Record::Messages {
            call: Some("call-two".into()),
            rows: vec![],
            gap: false,
            result: Some(usage::SubagentResult {
                mode: "parallel".into(),
                agents: vec![Some("reviewer".into()), Some("scout".into())],
                steps: vec![None, None],
                terminal_failure: false,
            }),
        },
    )?;
    assert!(reader.cursor.open_calls.is_empty());
    Ok(())
}

#[test]
fn a_persisted_assistant_call_is_open_until_its_persisted_result() -> Result<()> {
    use std::io::Write;

    let dir = tempfile::tempdir()?;
    let db = database(dir.path())?;
    db.execute("INSERT INTO sources VALUES('test','cli',NULL)", [])?;
    let path = dir.path().join("session.jsonl");
    std::fs::write(
        &path,
        concat!(
            r#"{"id":"event-assistant","type":"message","timestamp":"2026-12-19T00:00:01Z","message":{"role":"assistant","provider":"opengateway","model":"deepseek/deepseek-v4.1-flash-eco","responseId":"response-assistant","usage":{"input":10,"cacheRead":4,"cacheWrite":2,"output":3},"content":[{"type":"toolCall","id":"call-persisted","name":"subagent","arguments":{"agent":"reviewer","task":"review"}}]}}"#,
            "\n"
        ),
    )?;
    let mut cursor = Cursor::default();
    let mut reader = Reader {
        db: &db,
        source: "test",
        since: 0,
        cursor: &mut cursor,
    };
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
    let dir = tempfile::tempdir()?;
    let db = database(dir.path())?;
    db.execute("INSERT INTO sources VALUES('test','cli',NULL)", [])?;
    let mut cursor = Cursor::default();
    let mut reader = Reader {
        db: &db,
        source: "test",
        since: 100,
        cursor: &mut cursor,
    };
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
fn child_usage_uses_each_response_time_not_the_parent_result_time() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let db = database(dir.path())?;
    db.execute("INSERT INTO sources VALUES('test','cli',NULL)", [])?;
    let mut cursor = Cursor::default();
    let mut reader = Reader {
        db: &db,
        source: "test",
        since: 0,
        cursor: &mut cursor,
    };
    reader.observe(
        500,
        Record::Messages {
            call: None,
            rows: vec![
                (
                    "before-boundary".into(),
                    "model".into(),
                    "provider".into(),
                    [Some(10), Some(0), Some(0), Some(1)],
                    Some(400),
                ),
                (
                    "after-boundary".into(),
                    "model".into(),
                    "provider".into(),
                    [Some(20), Some(0), Some(0), Some(2)],
                    Some(600),
                ),
            ],
            gap: false,
            result: None,
        },
    )?;
    let mut stmt = db.prepare("SELECT at, input FROM events ORDER BY at")?;
    let rows = stmt
        .query_map([], |row| Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?)))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    assert_eq!(rows, vec![(400, 10), (600, 20)]);
    Ok(())
}
