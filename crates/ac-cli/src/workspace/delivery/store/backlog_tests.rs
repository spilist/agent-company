use super::*;

fn store() -> (tempfile::TempDir, Connection) {
    let root = tempfile::tempdir().unwrap();
    crate::workspace::store::initialize(root.path()).unwrap();
    let db = Connection::open(root.path().join("journal.sqlite3")).unwrap();
    db.execute_batch("PRAGMA foreign_keys = OFF").unwrap();
    (root, db)
}

fn request(db: &Connection, key: &str, operation: &str) {
    db.execute(
        "INSERT INTO workspace_requests(key,request,receipt)
         VALUES (?1,json_object('command',json_object('operation',?2)),'{}')",
        [key, operation],
    )
    .unwrap();
}

fn claim(db: &Connection, id: &str) {
    db.execute(
        "INSERT INTO workspace_deliveries(id,thread,session,generation,document,sent_at)
         VALUES (?1,'t','s',1,'{}','then')",
        [id],
    )
    .unwrap();
}

#[test]
fn an_observation_leaves_the_stamp_and_every_other_command_moves_it() {
    let (_root, db) = store();
    request(&db, "said", "comment");
    let before = stamp(&db).unwrap();
    request(&db, "watched", "observe");
    assert_eq!(stamp(&db).unwrap(), before);
    request(&db, "read", "acknowledge");
    assert_ne!(stamp(&db).unwrap(), before);
}

/// The withdrawn send's row is the next send's row, so neither a count nor a rowid tells them apart.
#[test]
fn a_send_that_takes_a_withdrawn_sends_row_moves_the_stamp() {
    let (_root, db) = store();
    claim(&db, "a");
    let first = stamp(&db).unwrap();
    db.execute("DELETE FROM workspace_deliveries WHERE id='a'", [])
        .unwrap();
    claim(&db, "b");
    assert_ne!(stamp(&db).unwrap(), first);
    let unseen = stamp(&db).unwrap();
    db.execute("UPDATE workspace_deliveries SET seen_at='now'", [])
        .unwrap();
    assert_ne!(stamp(&db).unwrap(), unseen);
}
