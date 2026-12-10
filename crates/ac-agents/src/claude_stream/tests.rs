use super::local::{local_path_under, projects_root};
use super::*;
use serde_json::json;
use std::io::Write;

#[test]
fn local_path_requires_the_exact_session_inside_projects() {
    let root = tempfile::tempdir().unwrap();
    let projects = root.path().join("projects");
    fs::create_dir_all(projects.join("checkout")).unwrap();
    let valid = projects.join("checkout/valid-session.jsonl");
    fs::write(&valid, b"{}\n").unwrap();
    assert_eq!(
        local_path_under(&projects, "valid-session", &valid).unwrap(),
        valid.canonicalize().unwrap()
    );
    assert!(local_path_under(&projects, "other", &valid).is_err());
    assert!(local_path_under(&projects, "../valid-session", &valid).is_err());
    let outside = root.path().join("valid-session.jsonl");
    fs::write(&outside, b"{}\n").unwrap();
    assert!(local_path_under(&projects, "valid-session", &outside).is_err());
}

#[test]
fn projects_root_uses_only_controller_configuration() {
    let home = Path::new("/home/fixture");
    let configured = Path::new("/var/provider-fixture");
    assert_eq!(
        projects_root(Some(home), None).unwrap(),
        home.join(".claude/projects")
    );
    assert_eq!(
        projects_root(Some(home), Some(configured)).unwrap(),
        configured.join("projects")
    );
    assert!(projects_root(Some(home), Some(Path::new("relative"))).is_err());
    assert!(projects_root(None, None).is_err());
}

fn row(id: &str, parent: Value, role: &str, content: Value) -> String {
    format!(
        "{}\n",
        json!({"uuid":id,"parentUuid":parent,"sessionId":"session","timestamp":"2026-12-10T00:00:00Z","type":role,"isSidechain":false,"promptSource":"typed","origin":{"kind":"human"},"message":{"content":content}})
    )
}
fn finish(db: &mut Connection, path: &Path) -> String {
    loop {
        if let (_, _, Some(digest)) = advance(db, path).unwrap() {
            return digest;
        }
    }
}
#[test]
fn resumes_and_pins_old_heads_while_verifying_append_only_bytes() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("transcript");
    let mut file = File::create(&path).unwrap();
    file.write_all(row("a", Value::Null, "user", json!("first")).as_bytes())
        .unwrap();
    for _ in 0..200_000 {
        file.write_all(b"{}\n").unwrap();
    }
    file.write_all(
        row(
            "b",
            json!("a"),
            "assistant",
            json!([{"type":"tool_use","id":"one","name":"Bash","input":{"command":"ac workspace apply"}}]),
        )
        .as_bytes(),
    )
    .unwrap();
    drop(file);
    let mut db = Connection::open(dir.path().join("capture.sqlite3")).unwrap();
    start(&mut db, &path, "session", "one").unwrap();
    assert!(advance(&mut db, &path).unwrap().2.is_none());
    drop(db);
    let mut db = Connection::open(dir.path().join("capture.sqlite3")).unwrap();
    start(&mut db, &path, "session", "one").unwrap();
    let first = finish(&mut db, &path);
    assert_eq!(
        sources(&db, "session", "one", &first).unwrap().events[0].id,
        "a"
    );
    let mut file = fs::OpenOptions::new().append(true).open(&path).unwrap();
    file.write_all(row("c", json!("b"), "user", json!("second")).as_bytes())
        .unwrap();
    file.write_all(
        row(
            "d",
            json!("c"),
            "assistant",
            json!([{"type":"tool_use","id":"two","name":"Bash","input":{"command":"ac workspace apply"}}]),
        )
        .as_bytes(),
    )
    .unwrap();
    drop(file);
    start(&mut db, &path, "session", "two").unwrap();
    let second = finish(&mut db, &path);
    assert_ne!(first, second);
    assert_eq!(
        sources(&db, "session", "one", &first).unwrap().events.len(),
        1
    );
    assert_eq!(
        sources(&db, "session", "two", &second)
            .unwrap()
            .events
            .len(),
        2
    );
    assert!(sources(&db, "session", "two", &first).is_err());
    let later = descendant_inputs(&db, "session", "two", "one", &second).unwrap();
    assert_eq!(
        later
            .events
            .iter()
            .map(|e| e.id.as_str())
            .collect::<Vec<_>>(),
        ["c"]
    );
    assert!(!later.earlier_unknown);
    assert!(descendant_inputs(&db, "session", "one", "two", &second).is_err());
    assert!(descendant_inputs(&db, "session", "two", "two", &second).is_err());
    let mut altered = fs::read(&path).unwrap();
    altered[2] ^= 1;
    fs::write(&path, &altered).unwrap();
    start(&mut db, &path, "session", "three").unwrap();
    assert!(advance(&mut db, &path).is_err());
    assert_eq!(
        sources(&db, "session", "one", &first).unwrap().events.len(),
        1
    );
    assert!(start(&mut db, &path, "foreign", "three").is_err());
}
#[test]
fn refuses_partial_changed_and_duplicate_input_without_advancing() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("transcript");
    fs::write(&path, b"{}\n{").unwrap();
    let mut db = Connection::open_in_memory().unwrap();
    start(&mut db, &path, "s", "t").unwrap();
    assert!(advance(&mut db, &path).is_err());
    assert_eq!(
        db.query_row("SELECT offset FROM capture", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        0
    );
    fs::write(&path, b"{}\n{}\n").unwrap();
    assert!(advance(&mut db, &path).is_err());
    let path2 = dir.path().join("duplicates");
    fs::write(
        &path2,
        format!(
            "{}{}",
            row("a", Value::Null, "user", json!("x")),
            row("a", Value::Null, "user", json!("y"))
        ),
    )
    .unwrap();
    let mut db2 = Connection::open_in_memory().unwrap();
    start(&mut db2, &path2, "session", "t").unwrap();
    assert!(advance(&mut db2, &path2).is_err());
    assert_eq!(
        db2.query_row("SELECT count(*) FROM rows", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        0
    );
}

#[test]
fn preserves_suffix_after_compaction_and_refuses_stored_corruption() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("source");
    let mut compact: Value =
        serde_json::from_str(&row("a", json!("old"), "user", json!("summary"))).unwrap();
    compact["isCompactSummary"] = json!(true);
    let text = format!(
        "{}{}\n{}{}",
        row(
            "old",
            Value::Null,
            "assistant",
            json!([{"type":"tool_use","id":"old-tool","name":"Bash","input":{"command":"old"}}])
        ),
        compact,
        row("b", json!("a"), "user", json!("request")),
        row(
            "c",
            json!("b"),
            "assistant",
            json!([{"type":"tool_use","id":"tool","name":"Bash","input":{"command":"ac workspace apply"}}])
        )
    );
    fs::write(&path, text).unwrap();
    let mut db = Connection::open_in_memory().unwrap();
    start(&mut db, &path, "session", "tool").unwrap();
    let head = finish(&mut db, &path);
    let found = sources(&db, "session", "tool", &head).unwrap();
    assert!(found.earlier_unknown);
    assert_eq!(found.events.len(), 1);
    assert_eq!(found.events[0].id, "b");
    assert!(descendant_inputs(&db, "session", "tool", "old-tool", &head).is_err());
    db.execute("UPDATE rows SET body=x'7b7d0a' WHERE id='b'", [])
        .unwrap();
    assert!(sources(&db, "session", "tool", &head).is_err());
}

#[test]
fn discarded_incomplete_extension_preserves_pinned_heads() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("source");
    fs::write(
        &path,
        format!(
            "{}{}",
            row("a", Value::Null, "user", json!("first")),
            row(
                "b",
                json!("a"),
                "assistant",
                json!([{"type":"tool_use","id":"one","name":"Bash","input":{"command":"ac workspace apply"}}])
            )
        ),
    )
    .unwrap();
    let mut db = Connection::open_in_memory().unwrap();
    start(&mut db, &path, "session", "one").unwrap();
    let old = finish(&mut db, &path);
    let mut file = fs::OpenOptions::new().append(true).open(&path).unwrap();
    file.write_all(b"{\"unfinished\"").unwrap();
    drop(file);
    start(&mut db, &path, "session", "two").unwrap();
    assert!(advance(&mut db, &path).is_ok());
    assert!(advance(&mut db, &path).is_err());
    discard_incomplete(&mut db, "session").unwrap();
    assert_eq!(
        sources(&db, "session", "one", &old).unwrap().events.len(),
        1
    );
    assert!(discard_incomplete(&mut db, "session").is_err());
}

#[test]
fn accepts_append_during_fixed_prefix_capture_and_rejects_rewrite() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("source");
    let mut file = File::create(&path).unwrap();
    file.write_all(row("a", Value::Null, "user", json!("request")).as_bytes())
        .unwrap();
    for _ in 0..200_000 {
        file.write_all(b"{}\n").unwrap();
    }
    file.write_all(row("b",json!("a"),"assistant",json!([{"type":"tool_use","id":"one","name":"Bash","input":{"command":"ac workspace apply"}}])).as_bytes()).unwrap();
    drop(file);
    let initial_size = fs::metadata(&path).unwrap().len();
    let mut db = Connection::open_in_memory().unwrap();
    start(&mut db, &path, "session", "one").unwrap();
    assert!(advance(&mut db, &path).unwrap().2.is_none());
    let mut file = fs::OpenOptions::new().append(true).open(&path).unwrap();
    file.write_all(row("c", json!("b"), "user", json!("later")).as_bytes())
        .unwrap();
    drop(file);
    start(&mut db, &path, "session", "one").unwrap();
    let head = finish(&mut db, &path);
    assert_eq!(
        db.query_row("SELECT size FROM heads WHERE digest=?1", [&head], |r| r
            .get::<_, i64>(0))
            .unwrap(),
        initial_size as i64
    );
    assert_eq!(
        sources(&db, "session", "one", &head).unwrap().events.len(),
        1
    );

    let mut db2 = Connection::open_in_memory().unwrap();
    start(&mut db2, &path, "session", "one").unwrap();
    assert!(advance(&mut db2, &path).unwrap().2.is_none());
    let mut data = fs::read(&path).unwrap();
    data[2] ^= 1;
    fs::write(&path, &data).unwrap();
    start(&mut db2, &path, "session", "one").unwrap();
    assert!(advance(&mut db2, &path).is_err());
    assert_eq!(
        db2.query_row("SELECT count(*) FROM heads", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        0
    );
}

#[test]
fn migrates_legacy_head_and_retains_both_sessions_across_restart() {
    let dir = tempfile::tempdir().unwrap();
    let old_path = dir.path().join("old.jsonl");
    let new_path = dir.path().join("new.jsonl");
    let original = format!(
        "{}{}",
        row("a", Value::Null, "user", json!("old request")),
        row(
            "b",
            json!("a"),
            "assistant",
            json!([{"type":"tool_use","id":"same-tool","name":"Bash","input":{"command":"old"}}])
        )
    );
    fs::write(&old_path, &original).unwrap();
    let new = original
        .replace("\"sessionId\":\"session\"", "\"sessionId\":\"new-session\"")
        .replace("old request", "new request");
    fs::write(&new_path, &new).unwrap();
    let digest = Sha256::digest(original.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<String>();
    let mut db = Connection::open(dir.path().join("archive.sqlite3")).unwrap();
    db.execute_batch("CREATE TABLE capture(id INTEGER PRIMARY KEY,path TEXT,stamp TEXT,session TEXT,tool TEXT,size INTEGER,offset INTEGER,hash BLOB,carry BLOB,complete INTEGER,digest TEXT); CREATE TABLE chunks(offset INTEGER PRIMARY KEY,bytes BLOB); CREATE TABLE rows(id TEXT PRIMARY KEY,body BLOB,finish INTEGER); CREATE TABLE tools(id TEXT PRIMARY KEY,row_id TEXT,hits INTEGER); CREATE TABLE heads(digest TEXT PRIMARY KEY,size INTEGER);").unwrap();
    let metadata = fs::metadata(&old_path).unwrap();
    db.execute(
        "INSERT INTO capture VALUES(1,?1,?2,'session','same-tool',?3,?3,x'00',x'',1,?4)",
        params![
            old_path.canonicalize().unwrap().to_string_lossy().as_ref(),
            stamp(&metadata).unwrap(),
            original.len() as i64,
            &digest
        ],
    )
    .unwrap();
    db.execute("INSERT INTO chunks VALUES(0,?1)", [original.as_bytes()])
        .unwrap();
    let lines: Vec<_> = original.split_inclusive('\n').collect();
    db.execute(
        "INSERT INTO rows VALUES('a',?1,?2)",
        params![lines[0].as_bytes(), lines[0].len() as i64],
    )
    .unwrap();
    db.execute(
        "INSERT INTO rows VALUES('b',?1,?2)",
        params![lines[1].as_bytes(), original.len() as i64],
    )
    .unwrap();
    db.execute("INSERT INTO tools VALUES('same-tool','b',1)", [])
        .unwrap();
    db.execute(
        "INSERT INTO heads VALUES(?1,?2)",
        params![&digest, original.len() as i64],
    )
    .unwrap();
    prepare(&mut db).unwrap();
    assert_eq!(
        sources(&db, "session", "same-tool", &digest)
            .unwrap()
            .events
            .len(),
        1
    );
    start(&mut db, &new_path, "new-session", "same-tool").unwrap();
    let second = finish(&mut db, &new_path);
    assert_eq!(
        sources(&db, "new-session", "same-tool", &second)
            .unwrap()
            .events
            .len(),
        1
    );
    drop(db);
    let mut db = Connection::open(dir.path().join("archive.sqlite3")).unwrap();
    prepare(&mut db).unwrap();
    assert_eq!(
        sources(&db, "session", "same-tool", &digest)
            .unwrap()
            .events
            .len(),
        1
    );
    assert_eq!(
        sources(&db, "new-session", "same-tool", &second)
            .unwrap()
            .events
            .len(),
        1
    );
    assert!(sources(&db, "new-session", "same-tool", &digest).is_err());
}

#[test]
fn full_session_capacity_refuses_without_evicting_pinned_entries() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("source");
    fs::write(&path, b"{}\n").unwrap();
    let mut db = Connection::open_in_memory().unwrap();
    prepare(&mut db).unwrap();
    for i in 0..SESSION_LIMIT {
        db.execute(
            "INSERT INTO capture VALUES(?1,?2,'stamp','tool',0,0,x'00',x'',1,'head')",
            params![format!("session-{i}"), format!("/source-{i}")],
        )
        .unwrap();
    }
    assert!(start(&mut db, &path, "new-session", "tool").is_err());
    assert_eq!(
        db.query_row("SELECT count(*) FROM capture", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        SESSION_LIMIT
    );
}

#[test]
fn unmarked_input_prevents_fallback_to_older_human_but_tool_results_do_not() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("source");
    let mut unknown: Value =
        serde_json::from_str(&row("unknown", json!("old"), "user", json!("unmarked"))).unwrap();
    unknown.as_object_mut().unwrap().remove("promptSource");
    unknown.as_object_mut().unwrap().remove("origin");
    let result = row(
        "result",
        json!("unknown"),
        "user",
        json!([{"type":"tool_result","tool_use_id":"previous","content":"done"}]),
    );
    let tool = row(
        "tool-row",
        json!("result"),
        "assistant",
        json!([{"type":"tool_use","id":"tool","name":"Bash","input":{"command":"run"}}]),
    );
    fs::write(
        &path,
        format!(
            "{}{}\n{}{}",
            row("old", Value::Null, "user", json!("older human")),
            unknown,
            result,
            tool
        ),
    )
    .unwrap();
    let mut db = Connection::open_in_memory().unwrap();
    start(&mut db, &path, "session", "tool").unwrap();
    let head = finish(&mut db, &path);
    let prefix = sources(&db, "session", "tool", &head).unwrap();
    assert!(prefix.input_unknown);
    assert!(prefix.nearest_input_unknown);
    assert_eq!(
        prefix
            .events
            .iter()
            .map(|e| e.id.as_str())
            .collect::<Vec<_>>(),
        ["old"]
    );

    let known_path = dir.path().join("known");
    let result = row(
        "result",
        json!("old"),
        "user",
        json!([{"type":"tool_result","tool_use_id":"previous","content":"done"}]),
    );
    fs::write(
        &known_path,
        format!(
            "{}{}{}",
            row("old", Value::Null, "user", json!("human")),
            result,
            row(
                "tool-row",
                json!("result"),
                "assistant",
                json!([{"type":"tool_use","id":"tool","name":"Bash","input":{"command":"run"}}])
            )
        ),
    )
    .unwrap();
    let mut known_db = Connection::open_in_memory().unwrap();
    start(&mut known_db, &known_path, "session", "tool").unwrap();
    let known_head = finish(&mut known_db, &known_path);
    let known = sources(&known_db, "session", "tool", &known_head).unwrap();
    assert!(!known.input_unknown);
    assert!(!known.nearest_input_unknown);

    let mut later = fs::OpenOptions::new().append(true).open(&path).unwrap();
    later
        .write_all(row("new", json!("tool-row"), "user", json!("new human")).as_bytes())
        .unwrap();
    later
        .write_all(
            row(
                "new-tool",
                json!("new"),
                "assistant",
                json!([{"type":"tool_use","id":"next","name":"Bash","input":{"command":"next"}}]),
            )
            .as_bytes(),
        )
        .unwrap();
    drop(later);
    start(&mut db, &path, "session", "next").unwrap();
    let next = finish(&mut db, &path);
    let prefix = sources(&db, "session", "next", &next).unwrap();
    assert!(prefix.input_unknown);
    assert!(!prefix.nearest_input_unknown);
    assert_eq!(prefix.events.last().unwrap().id, "new");
}
