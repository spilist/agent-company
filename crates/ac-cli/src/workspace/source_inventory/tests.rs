use super::*;

#[test]
fn pages_preserve_unknowns_and_reach_later_records() {
    let db = Connection::open_in_memory().unwrap();
    db.execute_batch("CREATE TABLE workspace_grants(id TEXT, revoked_at TEXT, document TEXT, session TEXT); CREATE TABLE workspace_commissions(id TEXT, revoked_at TEXT, document TEXT, session TEXT, generation INTEGER);").unwrap();
    for n in 0..34 {
        let source = if n == 1 {
            "x".repeat(70_000)
        } else {
            "small".into()
        };
        let doc = if n == 2 {
            json!({"source": 7}).to_string()
        } else {
            json!({"source":{"session":source,"event":"e","snapshot":"s"}}).to_string()
        };
        db.execute(
            "INSERT INTO workspace_grants VALUES (?1,NULL,?2,'example')",
            params![format!("g{n}"), doc],
        )
        .unwrap();
    }
    let first = page(&db, None).unwrap();
    assert_eq!(first["entries"].as_array().unwrap().len(), 32);
    assert_eq!(first["entries"][1]["source_coverage"], "unknown");
    assert_eq!(first["entries"][2]["source_coverage"], "unknown");
    assert_eq!(first["entries"][0]["human_origin"], "unknown");
    let second = page(&db, first["next_cursor"].as_str()).unwrap();
    assert_eq!(second["entries"].as_array().unwrap().len(), 2);
    assert_eq!(second["entries"][1]["id"], "g33");
    assert_eq!(second["next_cursor"], "commissions:0");
    assert!(page(&db, Some("grants:-1")).is_err());
}
