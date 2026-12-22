use crate::workspace::store;
use serde_json::json;

#[test]
fn briefs_follow_their_rows_and_every_start_fills_them_again() {
    let dir = tempfile::tempdir().unwrap();
    store::initialize(dir.path()).unwrap();
    let db = crate::storage::database(&dir.path().join("journal.sqlite3")).unwrap();
    let missing = || -> i64 {
        db.query_row(
            "SELECT (SELECT COUNT(*) FROM (SELECT * FROM workspace_brief_rows EXCEPT SELECT * FROM workspace_briefs))
                  + (SELECT COUNT(*) FROM (SELECT * FROM workspace_briefs EXCEPT SELECT * FROM workspace_brief_rows))",
            [],
            |r| r.get(0),
        )
        .unwrap()
    };
    let title = || -> String {
        db.query_row("SELECT json_extract(document,'$.revisions[0].title') FROM workspace_briefs WHERE kind='task'", [], |r| r.get(0))
            .unwrap()
    };
    let task = json!({"id":"t","state":{"phase":"pending"},"revisions":[{"title":"One","requirements":"long"}],"reports":[],"assessments":[]});
    let mission =
        json!({"id":"m","revisions":[{"original":{"content":["long"]},"before":[],"after":[]}]});
    db.execute(
        "INSERT INTO missions(id,document) VALUES ('m',?1)",
        [mission.to_string()],
    )
    .unwrap();
    db.execute(
        "INSERT INTO tasks(id,mission,document) VALUES ('t','m',?1)",
        [task.to_string()],
    )
    .unwrap();
    assert_eq!((title().as_str(), missing()), ("One", 0));
    let renamed = task.to_string().replace("One", "Two");
    db.execute("UPDATE tasks SET document=?1", [&renamed])
        .unwrap();
    assert_eq!((title().as_str(), missing()), ("Two", 0));
    db.execute_batch("BEGIN").unwrap();
    let lost = task.to_string().replace("One", "Lost");
    db.execute("UPDATE tasks SET document=?1", [&lost]).unwrap();
    assert_eq!(title(), "Lost");
    db.execute_batch("ROLLBACK").unwrap();
    assert_eq!((title().as_str(), missing()), ("Two", 0));
    db.execute_batch("UPDATE workspace_briefs SET document=json_set(document,'$.revisions[0].title','Old') WHERE kind='task'; DELETE FROM workspace_briefs WHERE kind='mission';")
        .unwrap();
    assert_eq!((title().as_str(), missing()), ("Old", 3));
    store::initialize(dir.path()).unwrap();
    assert_eq!((title().as_str(), missing()), ("Two", 0));
    let mut before = String::new();
    for kind in ["trigger", "view", "table"] {
        let named: Vec<String> = db
            .prepare(
                "SELECT name FROM sqlite_schema WHERE type=?1 AND name GLOB 'workspace_brief*'",
            )
            .unwrap()
            .query_map([kind], |r| r.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert!(!named.is_empty());
        for name in named {
            before += &format!("DROP {kind} {name};");
        }
    }
    db.execute_batch(&before).unwrap();
    let restored = task.to_string().replace("One", "Restored");
    db.execute("UPDATE tasks SET document=?1", [&restored])
        .unwrap();
    store::initialize(dir.path()).unwrap();
    assert_eq!((title().as_str(), missing()), ("Restored", 0));
    db.execute_batch("DELETE FROM tasks; DELETE FROM missions;")
        .unwrap();
    let left: i64 = db
        .query_row("SELECT COUNT(*) FROM workspace_briefs", [], |r| r.get(0))
        .unwrap();
    assert_eq!(left, 0);
}
