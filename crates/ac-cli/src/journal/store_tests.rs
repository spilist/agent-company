#[test]
fn a_transaction_that_records_nothing_leaves_the_store_unchanged_for_its_readers() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("journal.sqlite3");
    let mut db = crate::storage::database(&path).unwrap();
    super::begin(&mut db).unwrap().commit().unwrap();
    let reader = crate::storage::database(&path).unwrap();
    let version = || {
        reader
            .query_row("PRAGMA data_version", [], |r| r.get::<_, i64>(0))
            .unwrap()
    };
    let before = version();
    super::begin(&mut db).unwrap().commit().unwrap();
    assert_eq!(version(), before);
}

#[test]
fn a_store_from_each_recent_schema_reaches_the_same_tables_and_keeps_its_rows() {
    let schema = |db: &rusqlite::Connection| {
        db.prepare("SELECT type,name,sql FROM sqlite_master ORDER BY type,name")
            .unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .unwrap()
            .collect::<rusqlite::Result<Vec<(String, String, Option<String>)>>>()
            .unwrap()
    };
    let recent = [
        "mission_outcomes",
        "workspace_issue_watches",
        "workspace_tailscale_plans",
        "workspace_report_gates",
    ];
    for (version, missing) in [
        (26, &recent[..]),
        (26, &recent[..3]),
        (27, &recent[..2]),
        (28, &recent[..1]),
        (29, &[][..]),
    ] {
        let mut db = rusqlite::Connection::open_in_memory().unwrap();
        super::begin(&mut db).unwrap().commit().unwrap();
        let current = schema(&db);
        let gates = !missing.contains(&"workspace_report_gates");
        if gates {
            db.execute(
                "INSERT INTO workspace_report_gates VALUES ('r','pass','seen','then')",
                [],
            )
            .unwrap();
        }
        for table in missing {
            db.execute_batch(&format!("DROP TABLE {table}")).unwrap();
        }
        db.pragma_update(None, "user_version", version).unwrap();
        super::begin(&mut db).unwrap().commit().unwrap();
        assert_eq!(schema(&db), current, "from {version} without {missing:?}");
        let reached: u32 = db
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .unwrap();
        assert_eq!(reached, super::SCHEMA_VERSION);
        let kept: i64 = db
            .query_row("SELECT count(*) FROM workspace_report_gates", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(kept, i64::from(gates));
    }
}
