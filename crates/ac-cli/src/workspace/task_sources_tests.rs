use super::*;
use rusqlite::Connection;

fn view(thread_session: &str, provider: &str) -> Value {
    json!({
        "threads": [{"id": "t1", "session": thread_session, "target": {"kind": "task", "id": "task-1"}}],
        "sessions": [{"id": thread_session, "provider_session": provider}],
        "work_sources": [],
    })
}

#[test]
fn resolves_thread_session_to_provider_session() {
    let v = resolve(&view("main", "prov-1"), "task-1");
    assert_eq!(v["provider_session"], "prov-1");
    assert_eq!(v["session"], "main");
}

#[test]
fn missing_thread_is_unknown_with_cause() {
    let v = resolve(&view("main", "prov-1"), "other");
    assert_eq!(v["state"], "unknown");
    assert_eq!(v["cause"], "opener_not_found");
}

#[test]
fn no_captured_row_is_hook_absent() {
    let db = Connection::open_in_memory().unwrap();
    db.execute_batch("CREATE TABLE input_event (id INTEGER PRIMARY KEY, session TEXT NOT NULL, turn TEXT NOT NULL, text TEXT NOT NULL, checkout TEXT, at INTEGER);").unwrap();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("inputs.sqlite3");
    {
        let out = Connection::open(&path).unwrap();
        out.execute_batch("CREATE TABLE input_event (id INTEGER PRIMARY KEY, session TEXT NOT NULL, turn TEXT NOT NULL, text TEXT NOT NULL, checkout TEXT, at INTEGER);").unwrap();
    }
    let r = last_captured(&path, "prov-1", 100);
    assert_eq!(r["state"], "unknown");
    assert_eq!(r["cause"], "hook_absent");
}

#[test]
fn captured_row_with_checkout_is_ready() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("inputs.sqlite3");
    {
        let db = Connection::open(&path).unwrap();
        db.execute_batch("CREATE TABLE input_event (id INTEGER PRIMARY KEY, session TEXT NOT NULL, turn TEXT NOT NULL, text TEXT NOT NULL, checkout TEXT, at INTEGER);").unwrap();
        db.execute("INSERT INTO input_event(session,turn,text,checkout,at) VALUES ('prov-1','t','toggle icon','/repo',1)", []).unwrap();
    }
    let r = last_captured(&path, "prov-1", 100);
    assert_eq!(r["state"], "ready");
    assert_eq!(r["text"], "toggle icon");
}

#[test]
fn null_checkout_is_checkout_missing_not_ready() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("inputs.sqlite3");
    {
        let db = Connection::open(&path).unwrap();
        db.execute_batch("CREATE TABLE input_event (id INTEGER PRIMARY KEY, session TEXT NOT NULL, turn TEXT NOT NULL, text TEXT NOT NULL, checkout TEXT, at INTEGER);").unwrap();
        db.execute("INSERT INTO input_event(session,turn,text,checkout,at) VALUES ('prov-1','t','secret',NULL,1)", []).unwrap();
    }
    let r = last_captured(&path, "prov-1", 100);
    assert_eq!(r["state"], "unknown");
    assert_eq!(r["cause"], "checkout_missing");
}

#[test]
fn taken_task_resolves_opener_not_worker() {
    let v = json!({
        "threads": [{"id": "t1", "session": "worker", "target": {"kind": "task", "id": "task-1"}}],
        "sessions": [{"id": "main", "provider_session": "prov-main"}, {"id": "worker", "provider_session": "prov-worker"}],
        "work_sources": [],
        "interpretations": [],
        "comments": [{"id": "c1", "thread": "task-1", "actor": "main", "body": "open"}],
    });
    let r = resolve(&v, "task-1");
    assert_eq!(r["session"], "main");
    assert_eq!(r["provider_session"], "prov-main");
}

#[test]
fn work_interpretation_names_opener_over_thread_session() {
    let v = json!({
        "threads": [{"id": "t1", "session": "worker", "target": {"kind": "task", "id": "task-1"}}],
        "sessions": [{"id": "main", "provider_session": "prov-main"}, {"id": "worker", "provider_session": "prov-worker"}],
        "work_sources": [],
        "interpretations": [{"kind": "work", "object": "task-1", "thread": "t9", "actor": "main"}],
        "comments": [],
    });
    let r = resolve(&v, "task-1");
    assert_eq!(r["provider_session"], "prov-main");
}

#[test]
fn latest_row_wins_and_null_latest_does_not_fall_back() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("inputs.sqlite3");
    {
        let db = Connection::open(&path).unwrap();
        db.execute_batch("CREATE TABLE input_event (id INTEGER PRIMARY KEY, session TEXT NOT NULL, turn TEXT NOT NULL, text TEXT NOT NULL, checkout TEXT, at INTEGER);").unwrap();
        db.execute("INSERT INTO input_event(session,turn,text,checkout,at) VALUES ('prov-1','t','first','/repo',1)", []).unwrap();
        db.execute("INSERT INTO input_event(session,turn,text,checkout,at) VALUES ('prov-1','t','second','/repo',2)", []).unwrap();
    }
    let r = last_captured(&path, "prov-1", 3);
    assert_eq!(r["text"], "second");
    let dir2 = tempfile::tempdir().unwrap();
    let path2 = dir2.path().join("inputs.sqlite3");
    {
        let db = Connection::open(&path2).unwrap();
        db.execute_batch("CREATE TABLE input_event (id INTEGER PRIMARY KEY, session TEXT NOT NULL, turn TEXT NOT NULL, text TEXT NOT NULL, checkout TEXT, at INTEGER);").unwrap();
        db.execute("INSERT INTO input_event(session,turn,text,checkout,at) VALUES ('prov-1','t','first','/repo',1)", []).unwrap();
        db.execute("INSERT INTO input_event(session,turn,text,checkout,at) VALUES ('prov-1','t','latest',NULL,2)", []).unwrap();
    }
    let r2 = last_captured(&path2, "prov-1", 3);
    assert_eq!(r2["state"], "unknown");
    assert_eq!(r2["cause"], "checkout_missing");
}

#[test]
fn terminal_input_after_the_task_opened_is_counted_without_author() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("inputs.sqlite3");
    {
        let db = Connection::open(&path).unwrap();
        db.execute_batch("CREATE TABLE input_event (id INTEGER PRIMARY KEY, session TEXT NOT NULL, turn TEXT NOT NULL, text TEXT NOT NULL, checkout TEXT, at INTEGER);").unwrap();
        for (text, at) in [
            ("before", Some(10)),
            ("at open", Some(20)),
            ("after", Some(30)),
            ("legacy", None),
        ] {
            db.execute("INSERT INTO input_event(session,turn,text,checkout,at) VALUES ('prov-1','t',?1,'/repo',?2)", params![text, at]).unwrap();
        }
    }
    let r = terminal_after(&path, "prov-1", 20, 1);
    assert_eq!(r["captured_after_open"], 2);
    assert_eq!(r["undated"], 1);
    assert_eq!(r["authorship"], "unknown");
    assert_eq!(r["read"], json!(["prov-1", "1"]));
    assert!(r.get("text").is_none());
    let gone = terminal_after(&dir.path().join("absent.sqlite3"), "prov-1", 20, 0);
    assert_eq!(gone["state"], "unknown");
}

#[test]
fn the_reader_takes_only_ids_that_pass_whole_as_one_argument() {
    assert_eq!(
        reader_arguments("-x 'a b $HOME;\"\nz", 7),
        Some(json!(["-x 'a b $HOME;\"\nz", "7"]))
    );
    assert_eq!(reader_arguments("a\0b", 7), None);
    assert_eq!(reader_arguments("", 7), None);
    assert_eq!(reader_arguments("p", -1), None);
    assert!(reader_arguments(&"x".repeat(ARGUMENT_BYTES), 0).is_some());
    assert_eq!(reader_arguments(&"x".repeat(ARGUMENT_BYTES + 1), 0), None);
}

#[test]
fn missing_table_is_read_error_not_hook_absent() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("inputs.sqlite3");
    {
        let db = Connection::open(&path).unwrap();
        db.execute_batch("CREATE TABLE other (id INTEGER);")
            .unwrap();
    }
    let r = last_captured(&path, "prov-1", 100);
    assert_eq!(r["cause"], "read_error");
}

#[test]
fn message_content_cannot_filter_or_attribute_captured_input() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("inputs.sqlite3");
    let db = Connection::open(&path).unwrap();
    db.execute_batch("CREATE TABLE input_event (id INTEGER PRIMARY KEY, session TEXT NOT NULL, turn TEXT NOT NULL, text TEXT NOT NULL, checkout TEXT, at INTEGER);").unwrap();
    for text in ["hello", "<task-notification> x", "Explain pasted_content"] {
        db.execute("INSERT INTO input_event(session,turn,text,checkout,at) VALUES ('prov-1','t',?1,'/repo',2)", [text]).unwrap();
        let r = last_captured(&path, "prov-1", 3);
        assert_eq!(r["text"], text);
        assert_eq!(r["authorship"], "unknown");
        assert_eq!(r["relevance"], "unknown");
    }
}

#[test]
fn post_task_human_is_ignored_and_same_second_is_excluded() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("inputs.sqlite3");
    {
        let db = Connection::open(&path).unwrap();
        db.execute_batch("CREATE TABLE input_event (id INTEGER PRIMARY KEY, session TEXT NOT NULL, turn TEXT NOT NULL, text TEXT NOT NULL, checkout TEXT, at INTEGER);").unwrap();
        db.execute("INSERT INTO input_event(session,turn,text,checkout,at) VALUES ('prov-1','t','before task','/repo',10)", []).unwrap();
        db.execute("INSERT INTO input_event(session,turn,text,checkout,at) VALUES ('prov-1','t','same second','/repo',20)", []).unwrap();
        db.execute("INSERT INTO input_event(session,turn,text,checkout,at) VALUES ('prov-1','t','after task','/repo',30)", []).unwrap();
    }
    assert_eq!(last_captured(&path, "prov-1", 20)["text"], "before task");
    assert_eq!(last_captured(&path, "prov-1", 30)["text"], "same second");
    assert_eq!(last_captured(&path, "prov-1", 31)["text"], "after task");
}

#[test]
fn row_only_after_task_is_at_missing_not_hook_absent() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("inputs.sqlite3");
    {
        let db = Connection::open(&path).unwrap();
        db.execute_batch("CREATE TABLE input_event (id INTEGER PRIMARY KEY, session TEXT NOT NULL, turn TEXT NOT NULL, text TEXT NOT NULL, checkout TEXT, at INTEGER);").unwrap();
        db.execute("INSERT INTO input_event(session,turn,text,checkout,at) VALUES ('prov-1','t','later words','/repo',50)", []).unwrap();
    }
    let r = last_captured(&path, "prov-1", 20);
    assert_eq!(r["state"], "unknown");
    assert_eq!(r["cause"], "at_missing");
}

#[test]
fn null_at_row_is_at_missing() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("inputs.sqlite3");
    {
        let db = Connection::open(&path).unwrap();
        db.execute_batch("CREATE TABLE input_event (id INTEGER PRIMARY KEY, session TEXT NOT NULL, turn TEXT NOT NULL, text TEXT NOT NULL, checkout TEXT, at INTEGER);").unwrap();
        db.execute("INSERT INTO input_event(session,turn,text,checkout,at) VALUES ('prov-1','t','legacy',NULL,NULL)", []).unwrap();
    }
    let r = last_captured(&path, "prov-1", 20);
    assert_eq!(r["cause"], "at_missing");
}
