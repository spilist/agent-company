use super::*;
use crate::workspace::worker::usage::database;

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
