use super::*;

#[test]
fn same_second_records_across_retro_commit_are_counted_once() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let mut db = crate::storage::database(&root.join("journal.sqlite3"))?;
    crate::journal::store::begin(&mut db)?.commit()?;
    tick_at(root, "2026-01-01T00:00:00Z")?;
    let fixture: serde_json::Value =
        serde_json::from_str(include_str!("../fixtures/schema3.json"))?;
    let mission = &fixture["tables"]["missions"]["rows"][0];
    let task = &fixture["tables"]["tasks"]["rows"][0];
    let mut document: serde_json::Value = serde_json::from_str(task[2].as_str().unwrap())?;
    document["assessments"][0]["recorded_at"] = serde_json::json!("2026-01-03T00:00:00.100Z");
    document["reports"][0]["outcome"] = serde_json::json!("waiting");
    document["reports"][0]["recorded_at"] = serde_json::json!("2026-01-03T00:00:00.200Z");
    db.execute(
        "INSERT INTO missions(id,document) VALUES (?1,?2)",
        params![mission[0].as_str().unwrap(), mission[1].as_str().unwrap()],
    )?;
    db.execute(
        "INSERT INTO tasks(id,mission,document) VALUES (?1,?2,?3)",
        params![
            task[0].as_str().unwrap(),
            task[1].as_str().unwrap(),
            document.to_string()
        ],
    )?;
    db.execute_batch(
        "INSERT INTO journal(key,object,request,receipt) VALUES ('ws-accept','ws-original-task','{}','{}');
         INSERT INTO journal(key,object,request,receipt) VALUES ('ws-report','ws-original-task','{}','{}');
         INSERT INTO workspace_threads(id,target_key,target,revision,generation) VALUES ('discussion','main','{}',1,1);
         INSERT INTO workspace_questions(id,thread,document) VALUES ('q-pre','discussion','{}');
         INSERT INTO workspace_comments(id,thread,actor,body,recorded_at,source,digest)
         VALUES ('pre-only','discussion','commander','pre decision','2026-01-03T00:00:00.300Z','{}','test');
         INSERT INTO workspace_answers(id,question) VALUES ('pre-only','q-pre');",
    )?;
    assert!(tick_at(root, "2026-01-03T00:00:00.900Z")?.is_none());
    let first = view(&db)?.latest.unwrap();
    let first_body: String = db.query_row(
        "SELECT body FROM workspace_comments WHERE thread=?1",
        [&first.thread],
        |r| r.get(0),
    )?;
    assert!(first_body.contains("끝난 일 · 총 1건"), "{first_body}");
    assert!(first_body.contains("2026-01-03T00:00:00.100Z"));
    assert!(first_body.contains("막힌 일 · 총 1건"), "{first_body}");
    assert!(first_body.contains("2026-01-03T00:00:00.200Z"));
    assert!(first_body.contains("사령관 결정 · 총 1건"), "{first_body}");
    assert!(first_body.contains("pre-only"));

    let mut after = document.clone();
    let mut assessment = after["assessments"][0].clone();
    assessment["id"] = serde_json::json!("ws-accept-after");
    assessment["recorded_at"] = serde_json::json!("2026-01-03T00:00:00.850Z");
    after["assessments"]
        .as_array_mut()
        .unwrap()
        .push(assessment);
    let mut report = after["reports"][0].clone();
    report["id"] = serde_json::json!("ws-report-after");
    report["recorded_at"] = serde_json::json!("2026-01-02T12:00:00Z");
    after["reports"].as_array_mut().unwrap().push(report);
    db.execute(
        "UPDATE tasks SET document=?1 WHERE id='ws-original-task'",
        [after.to_string()],
    )?;
    db.execute_batch(
        "INSERT INTO journal(key,object,request,receipt) VALUES ('ws-accept-after','ws-original-task','{}','{}');
         INSERT INTO journal(key,object,request,receipt) VALUES ('ws-report-after','ws-original-task','{}','{}');
         INSERT INTO workspace_questions(id,thread,document) VALUES ('q-after','discussion','{}');
         INSERT INTO workspace_comments(id,thread,actor,body,recorded_at,source,digest)
         VALUES ('after-only','discussion','commander','after decision','2026-01-03T00:00:00.950Z','{}','test');
         INSERT INTO workspace_answers(id,question) VALUES ('after-only','q-after');
         INSERT INTO workspace_questions(id,thread,document) VALUES ('q-backdated','discussion','{}');
         INSERT INTO workspace_comments(id,thread,actor,body,recorded_at,source,digest)
         VALUES ('backdated-only','discussion','commander','backdated decision','2026-01-02T13:00:00Z','{}','test');
         INSERT INTO workspace_answers(id,question) VALUES ('backdated-only','q-backdated');",
    )?;
    assert!(tick_at(root, "2026-01-04T00:00:00Z")?.is_none());
    let second = view(&db)?.latest.unwrap();
    let second_body: String = db.query_row(
        "SELECT body FROM workspace_comments WHERE thread=?1",
        [&second.thread],
        |r| r.get(0),
    )?;
    assert!(second_body.contains("끝난 일 · 총 1건"), "{second_body}");
    assert_eq!(second_body.matches("2026-01-03T00:00:00.850Z").count(), 1);
    assert!(!second_body.contains("2026-01-03T00:00:00.100Z"));
    assert!(second_body.contains("막힌 일 · 총 1건"), "{second_body}");
    assert_eq!(second_body.matches("2026-01-02T12:00:00Z").count(), 1);
    assert!(!second_body.contains("2026-01-03T00:00:00.200Z"));
    assert!(
        second_body.contains("사령관 결정 · 총 2건"),
        "{second_body}"
    );
    assert_eq!(second_body.matches("after-only").count(), 1);
    assert_eq!(second_body.matches("backdated-only").count(), 1);
    assert!(!second_body.contains("pre-only"));

    assert!(tick_at(root, "2026-01-05T00:00:00Z")?.is_none());
    let third = view(&db)?.latest.unwrap();
    let third_body: String = db.query_row(
        "SELECT body FROM workspace_comments WHERE thread=?1",
        [&third.thread],
        |r| r.get(0),
    )?;
    assert!(
        third_body.contains("끝난 일\n- 해당 기록 없음"),
        "{third_body}"
    );
    assert!(
        third_body.contains("막힌 일\n- 해당 기록 없음"),
        "{third_body}"
    );
    assert!(
        third_body.contains("사령관 결정\n- 해당 기록 없음"),
        "{third_body}"
    );
    for old in [
        "pre-only",
        "after-only",
        "backdated-only",
        "2026-01-03T00:00:00.850Z",
        "2026-01-03T00:00:00.950Z",
        "2026-01-02T12:00:00Z",
        "2026-01-02T13:00:00Z",
    ] {
        assert!(!third_body.contains(old), "{old}: {third_body}");
    }
    Ok(())
}

#[test]
fn legacy_without_install_reconciles_backdated_assessment_once() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let mut db = crate::storage::database(&root.join("journal.sqlite3"))?;
    crate::journal::store::begin(&mut db)?.commit()?;
    tick_at(root, "2026-12-01T00:00:00Z")?;
    tick_at(root, "2026-12-02T00:00:00Z")?;
    db.execute_batch(
        "DELETE FROM workspace_settings WHERE key IN
            ('retro_install_unix','retro_journal_sequence','retro_request_sequence','retro_comment_sequence');",
    )?;
    let fixture: serde_json::Value =
        serde_json::from_str(include_str!("../fixtures/schema3.json"))?;
    let mission = &fixture["tables"]["missions"]["rows"][0];
    let task = &fixture["tables"]["tasks"]["rows"][0];
    let mut document: serde_json::Value = serde_json::from_str(task[2].as_str().unwrap())?;
    document["assessments"][0]["recorded_at"] = serde_json::json!("2026-11-01T00:00:00Z");
    db.execute(
        "INSERT INTO missions(id,document) VALUES (?1,?2)",
        params![mission[0].as_str().unwrap(), mission[1].as_str().unwrap()],
    )?;
    db.execute(
        "INSERT INTO tasks(id,mission,document) VALUES (?1,?2,?3)",
        params![
            task[0].as_str().unwrap(),
            task[1].as_str().unwrap(),
            document.to_string()
        ],
    )?;
    db.execute(
        "INSERT INTO journal(key,object,request,receipt) VALUES ('ws-accept','ws-original-task','{}','{}')",
        [],
    )?;
    assert!(tick_at(root, "2026-12-03T00:00:00Z")?.is_none());
    let first = view(&db)?.latest.unwrap();
    let first_body: String = db.query_row(
        "SELECT body FROM workspace_comments WHERE thread=?1",
        [&first.thread],
        |r| r.get(0),
    )?;
    assert!(
        first_body.contains("전체 기록을 한 번 대조"),
        "{first_body}"
    );
    assert!(
        first_body.contains("Legacy source preservation (ws-original-task, 2026-11-01T00:00:00Z)"),
        "{first_body}"
    );
    assert!(tick_at(root, "2026-12-04T00:00:00Z")?.is_none());
    let second = view(&db)?.latest.unwrap();
    let second_body: String = db.query_row(
        "SELECT body FROM workspace_comments WHERE thread=?1",
        [&second.thread],
        |r| r.get(0),
    )?;
    assert!(
        !second_body.contains("전체 기록을 한 번 대조"),
        "{second_body}"
    );
    assert!(
        !second_body.contains("2026-11-01T00:00:00Z"),
        "{second_body}"
    );
    assert!(
        second_body.contains("끝난 일\n- 해당 기록 없음"),
        "{second_body}"
    );
    Ok(())
}

#[test]
fn missing_comment_checkpoint_uses_previous_body_sequence() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let mut db = crate::storage::database(&root.join("journal.sqlite3"))?;
    crate::journal::store::begin(&mut db)?.commit()?;
    tick_at(root, "2026-01-01T00:00:00Z")?;
    tick_at(root, "2026-01-02T00:00:00Z")?;
    db.execute(
        "DELETE FROM workspace_settings WHERE key=?1",
        [COMMENT_CURSOR],
    )?;
    db.execute_batch(
        "INSERT INTO workspace_threads(id,target_key,target,revision,generation) VALUES ('discussion','main','{}',1,1);
         INSERT INTO workspace_questions(id,thread,document) VALUES ('q','discussion','{}');
         INSERT INTO workspace_comments(id,thread,actor,body,recorded_at,source,digest)
         VALUES ('after','discussion','commander','after decision','2026-01-02T00:00:00Z','{}','test');
         INSERT INTO workspace_answers(id,question) VALUES ('after','q');",
    )?;
    assert!(tick_at(root, "2026-01-03T00:00:00Z")?.is_none());
    let first = view(&db)?.latest.unwrap();
    let first_body: String = db.query_row(
        "SELECT body FROM workspace_comments WHERE thread=?1",
        [&first.thread],
        |r| r.get(0),
    )?;
    assert!(
        !first_body.contains("전체 기록을 한 번 대조"),
        "{first_body}"
    );
    assert_eq!(first_body.matches("after decision (after,").count(), 1);
    assert!(tick_at(root, "2026-01-04T00:00:00Z")?.is_none());
    let second = view(&db)?.latest.unwrap();
    let second_body: String = db.query_row(
        "SELECT body FROM workspace_comments WHERE thread=?1",
        [&second.thread],
        |r| r.get(0),
    )?;
    assert!(
        !second_body.contains("after decision (after,"),
        "{second_body}"
    );
    Ok(())
}
