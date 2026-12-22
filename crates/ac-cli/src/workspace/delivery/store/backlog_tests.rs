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

#[test]
fn a_reused_selection_rests_only_for_the_time_left_before_the_full_check() {
    let (root, _) = store();
    let db = crate::storage::read_database(&root.path().join("journal.sqlite3")).unwrap();
    let backlog = Backlog::default();
    let read = || {
        backlog
            .read(&db, root.path(), "http://fixture")
            .unwrap()
            .recheck
    };
    let age = |seconds| {
        backlog.0.lock().unwrap().as_mut().unwrap().1 =
            Instant::now() - Duration::from_secs(seconds);
    };
    assert_eq!(read(), FULL_CHECK);
    age(59);
    let left = read();
    assert!(
        left <= Duration::from_secs(1) && !left.is_zero(),
        "{left:?}"
    );
    age(60);
    assert_eq!(read(), FULL_CHECK);
}
