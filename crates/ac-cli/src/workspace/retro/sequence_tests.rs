use super::{clock_tests::*, *};
use serde_json::Value;

fn rows() -> Result<Value> {
    let fixture: Value = serde_json::from_str(include_str!("../fixtures/schema3.json"))?;
    Ok(fixture["tables"].clone())
}

fn task_document() -> Result<Value> {
    let document = &rows()?["tasks"]["rows"][0][2];
    Ok(serde_json::from_str(document.as_str().unwrap())?)
}

/// Stores the task's document and the journal entries that recorded its latest changes.
fn save(db: &Connection, document: &Value, recorded: &[&str]) -> Result<()> {
    let mission = &rows()?["missions"]["rows"][0];
    let id = mission[0].as_str();
    db.execute(
        "INSERT OR IGNORE INTO missions(id,document) VALUES (?1,?2)",
        [id, mission[1].as_str()],
    )?;
    db.execute(
        "INSERT INTO tasks(id,mission,document) VALUES ('ws-original-task',?1,?2) ON CONFLICT(id) DO UPDATE SET document=excluded.document",
        params![id, document.to_string()],
    )?;
    for key in recorded {
        db.execute("INSERT INTO journal(key,object,request,receipt) VALUES (?1,'ws-original-task','{}','{}')", [key])?;
    }
    Ok(())
}

#[test]
fn same_second_records_across_retro_commit_are_counted_once() -> Result<()> {
    let (dir, db) = fixture()?;
    let root = dir.path();
    tick_at(root, "2026-01-01T00:00:00Z")?;
    let counts = |body: &str, done: &str, blocked: &str, decided: &str| {
        for line in [
            format!("끝난 일{done}"),
            format!("막힌 일{blocked}"),
            format!("사령관 결정{decided}"),
        ] {
            assert!(body.contains(&line), "{line}: {body}");
        }
    };
    let mut document = task_document()?;
    document["assessments"][0]["recorded_at"] = json!("2026-01-03T00:00:00.100Z");
    document["reports"][0]["outcome"] = json!("waiting");
    document["reports"][0]["recorded_at"] = json!("2026-01-03T00:00:00.200Z");
    save(&db, &document, &["ws-accept", "ws-report"])?;
    decide(&db, "pre-only", "pre", "2026-01-03T00:00:00.300Z")?;
    let first = retro(root, &db, "2026-01-03T00:00:00.900Z")?;
    counts(&first, " · 총 1건", " · 총 1건", " · 총 1건");
    for shown in ["00:00:00.100Z", "00:00:00.200Z", "pre-only"] {
        assert!(first.contains(shown), "{shown}: {first}");
    }

    // The same second, and times earlier than the retro, are still later in sequence.
    for (list, id, at) in [
        ("assessments", "ws-accept-after", "2026-01-03T00:00:00.850Z"),
        ("assessments", "ws-accept-early", "2025-12-08T00:00:00Z"),
        ("reports", "ws-report-after", "2026-01-02T12:00:00Z"),
    ] {
        let mut next = document[list][0].clone();
        next["id"] = json!(id);
        next["recorded_at"] = json!(at);
        document[list].as_array_mut().unwrap().push(next);
    }
    save(
        &db,
        &document,
        &["ws-accept-after", "ws-accept-early", "ws-report-after"],
    )?;
    decide(&db, "after-only", "after", "2026-01-03T00:00:00.950Z")?;
    decide(&db, "backdated-only", "earlier", "2026-01-02T13:00:00Z")?;
    let second = retro(root, &db, "2026-01-04T00:00:00Z")?;
    counts(&second, " · 총 2건", " · 총 1건", " · 총 2건");
    for shown in [
        "00:00:00.850Z",
        "2025-12-08T00:00:00Z",
        "2026-01-02T12:00:00Z",
        "after-only",
        "backdated-only",
    ] {
        assert_eq!(second.matches(shown).count(), 1, "{shown}: {second}");
    }

    let third = retro(root, &db, "2026-01-05T00:00:00Z")?;
    let none = "\n- 해당 기록 없음";
    counts(&third, none, none, none);
    Ok(())
}

#[test]
fn a_store_without_cursors_reconciles_every_record_once_whatever_its_time() -> Result<()> {
    const WHOLE: &str = "전체 기록을 한 번 대조";
    for posted_before in [false, true] {
        let (dir, db) = fixture()?;
        let root = dir.path();
        tick_at(root, "2026-01-01T00:00:00Z")?;
        decide(&db, "old", "recognized later", "2025-12-31T23:00:00Z")?;
        if posted_before {
            retro(root, &db, "2026-01-02T00:01:37Z")?;
            db.execute("DELETE FROM workspace_settings WHERE key=?1", [INSTALL_KEY])?;
        }
        let mut document = task_document()?;
        document["assessments"][0]["recorded_at"] = json!("2025-11-01T00:00:00Z");
        save(&db, &document, &["ws-accept"])?;
        db.execute(
            "DELETE FROM workspace_settings WHERE key IN (?1,?2,?3)",
            [JOURNAL_CURSOR, REQUEST_CURSOR, COMMENT_CURSOR],
        )?;
        let accepted = "Legacy source preservation (ws-original-task, 2025-11-01T00:00:00Z)";
        let whole = retro(root, &db, "2026-01-03T00:00:00Z")?;
        for shown in [WHOLE, "recognized later", accepted] {
            assert!(whole.contains(shown), "{shown}: {whole}");
        }
        // The later recognition of an old answer is news, unlike the rest of the record.
        db.execute(
            "UPDATE workspace_questions SET document=?1",
            [r#"{"recognition":{"key":"recognize","recorded_at":"2026-01-01T23:00:30Z"}}"#],
        )?;
        db.execute(
            "INSERT INTO workspace_requests(key,request,receipt) VALUES ('recognize','{}','{}')",
            [],
        )?;
        let next = retro(root, &db, "2026-01-04T00:00:00Z")?;
        assert!(next.contains("recognized later"), "{next}");
        for old in [WHOLE, accepted] {
            assert!(!next.contains(old), "{old}: {next}");
        }
        let last = retro(root, &db, "2026-01-05T00:00:00Z")?;
        assert!(!last.contains("recognized later"), "{last}");
    }
    Ok(())
}

#[test]
fn missing_comment_checkpoint_uses_previous_body_sequence() -> Result<()> {
    let (dir, db) = fixture()?;
    let root = dir.path();
    tick_at(root, "2026-01-01T00:00:00Z")?;
    tick_at(root, "2026-01-02T00:00:00Z")?;
    db.execute(
        "DELETE FROM workspace_settings WHERE key=?1",
        [COMMENT_CURSOR],
    )?;
    decide(&db, "after", "after decision", "2026-01-02T00:00:00Z")?;
    let first = retro(root, &db, "2026-01-03T00:00:00Z")?;
    assert!(!first.contains("전체 기록을 한 번 대조"), "{first}");
    assert_eq!(first.matches("after decision (after,").count(), 1);
    let second = retro(root, &db, "2026-01-04T00:00:00Z")?;
    assert!(!second.contains("after decision (after,"), "{second}");
    Ok(())
}
