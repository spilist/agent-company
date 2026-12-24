//! `task-sources` at the CLI boundary: what a worker reads about a task's words and its opener's
//! terminal, and the member skill's lines that page that terminal.
use super::*;

/// The prompt store as the real prompt hook creates it: `session` types `text` now, after any task
/// the test has opened.
fn hook(state: &std::path::Path, session: &str, text: &str) {
    let mut child = std::process::Command::new(env!("CARGO_BIN_EXE_ac"))
        .args(["conversations", "context-hook", "codex"])
        .current_dir(state)
        .env("XDG_STATE_HOME", state)
        .env("HOME", state)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let event = json!({"hook_event_name":"UserPromptSubmit","session_id":session,"turn_id":"t","prompt":text});
    std::io::Write::write_all(
        &mut child.stdin.take().unwrap(),
        event.to_string().as_bytes(),
    )
    .unwrap();
    assert!(child.wait().unwrap().success());
}

fn store(state: &std::path::Path) -> rusqlite::Connection {
    rusqlite::Connection::open(state.join("agent-company/codex-inputs.sqlite3")).unwrap()
}

/// Rows at chosen times, numbered from 1, in the hook's own store; the hook stamps only the present.
fn inputs_db(state: &std::path::Path, rows: &[(&str, &str, i64)]) {
    hook(state, "fixture-store", "creates the store");
    let db = store(state);
    db.execute("DELETE FROM input_event", []).unwrap();
    for (session, text, at) in rows {
        db.execute(
            "INSERT INTO input_event(session,turn,text,checkout,at) VALUES (?1,'t',?2,'/repo',?3)",
            rusqlite::params![session, text, at],
        )
        .unwrap();
    }
}

fn task_sources(w: &Workspace, state: &std::path::Path, task: &str) -> Value {
    super::super::success(
        std::process::Command::new(env!("CARGO_BIN_EXE_ac"))
            .env("XDG_STATE_HOME", state)
            .args(["workspace", "task-sources"])
            .arg(&w.endpoint)
            .arg(w.credential("worker-b"))
            .arg(task)
            .output()
            .unwrap(),
    )
}

#[test]
fn verified_words_and_their_source_survive_a_terminal_that_cannot_be_resolved() {
    let w = Workspace::new();
    let request = "Conversation-first request with no main bound.";
    let thread = w.apply(
        "intent",
        "commander",
        json!({"operation":"discuss","target":{"kind":"main"},"body":request,"session":null}),
    )["result"]["thread"]
        .as_str()
        .unwrap()
        .to_owned();
    let mission = w.apply("goal", "commander", interpret(&w, &thread))["result"]["object"]
        .as_str()
        .unwrap()
        .to_owned();
    let unrouted =
        w.apply("unrouted", "commander", work(&w, &thread, &mission))["result"]["object"]
            .as_str()
            .unwrap()
            .to_owned();
    let mut routed = work(&w, &thread, &mission);
    routed["session"] = json!("worker-b");
    let routed = w.apply("routed", "commander", routed)["result"]["object"]
        .as_str()
        .unwrap()
        .to_owned();
    // The worker now holding the task has its own captured prompt; it is not the opener's.
    let state = tempfile::tempdir().unwrap();
    inputs_db(
        state.path(),
        &[("fixture-worker-b", "the worker's own prompt", 1)],
    );
    for task in [&unrouted, &routed] {
        let v = task_sources(&w, state.path(), task);
        assert_eq!(v["origin"]["words"], "verified", "{task}");
        assert_eq!(v["work_source"]["state"], "verified");
        assert_eq!(v["work_source"]["task"], *task);
        assert_eq!(v["work_source"]["thread"], thread);
        assert_eq!(
            v["work_source"]["messages"][0]["content"][0]["text"],
            request
        );
        assert_eq!(v["session"], "commander");
        assert!(v["provider_session"].is_null());
        assert_eq!(v["nearest_captured_input"]["state"], "unknown");
        assert_eq!(v["nearest_captured_input"]["cause"], "opener_not_found");
        assert!(v["nearest_captured_input"].get("text").is_none());
        assert_eq!(v["origin"]["later"]["terminal"]["state"], "unknown");
        assert!(v.get("state").is_none() && v.get("cause").is_none());
    }
}

/// One terminal's prompt store through the task's life, read by `task-sources` before and after
/// each write. The commander opened the task and has no registered terminal, so the terminal read
/// is that of the task's route, fixture-worker-a, as the contract's fallback for an open says; the
/// reader is worker-b. After each write: an input typed after the opening or in its second is never given as the nearest
/// earlier one, an earlier utterance never stands in for a nearest row that cannot be placed, and
/// a store that cannot be read stays unknown.
#[test]
fn an_earlier_or_later_input_never_stands_in_for_the_nearest_one_before_the_opening() {
    let w = Workspace::new();
    w.open();
    let state = tempfile::tempdir().unwrap();
    let path = state.path().join("agent-company/codex-inputs.sqlite3");
    let read = || task_sources(&w, state.path(), "ws-request-task");
    let unknown = |v: &Value, cause: &str| {
        let nearest = &v["nearest_captured_input"];
        assert_eq!(
            (&nearest["state"], &nearest["cause"]),
            (&json!("unknown"), &json!(cause)),
            "{v}"
        );
        assert!(nearest.get("text").is_none(), "{v}");
    };
    let v = read();
    assert_eq!(v["provider_session"], "fixture-worker-a");
    unknown(&v, "read_error");
    // No hook writes this: it stands for a nearest-input read that fails while the count, read
    // next, succeeds. The terminal is then not paged from the first input.
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    store(state.path()).execute_batch("CREATE TABLE input_event (id INTEGER PRIMARY KEY, session TEXT NOT NULL, at INTEGER); INSERT INTO input_event(session,at) VALUES ('fixture-worker-a',1),('fixture-worker-a',4102444800);").unwrap();
    let v = read();
    unknown(&v, "read_error");
    let terminal = &v["origin"]["later"]["terminal"];
    assert_eq!(
        (&terminal["state"], &terminal["cause"]),
        (&json!("unknown"), &json!("read_error")),
        "{v}"
    );
    assert!(terminal.get("read").is_none());
    assert_eq!(v["origin"]["words"], "verified");
    // A first write that stopped before creating its table: the missing-table case.
    std::fs::write(&path, b"").unwrap();
    unknown(&read(), "read_error");
    // The reading worker types first; that is not the read terminal.
    hook(state.path(), "fixture-worker-b", "the worker's own prompt");
    unknown(&read(), "hook_absent");
    let db = store(state.path());
    let write = |text: &str, checkout: Option<&str>, at: Option<i64>| {
        db.execute(
            "INSERT INTO input_event(session,turn,text,checkout,at) VALUES ('fixture-worker-a','t',?1,?2,?3)",
            rusqlite::params![text, checkout, at],
        )
        .unwrap();
        db.last_insert_rowid().to_string()
    };
    // An older hook generation's undated row alone, then the route typing after the opening alone,
    // each counts as captured input that cannot be placed before the opening.
    write("undated", None, None);
    unknown(&read(), "at_missing");
    db.execute("DELETE FROM input_event WHERE text = 'undated'", [])
        .unwrap();
    hook(state.path(), "fixture-worker-a", "typed after the opening");
    unknown(&read(), "at_missing");
    write("undated", None, None);
    let v = read();
    unknown(&v, "at_missing");
    let terminal = &v["origin"]["later"]["terminal"];
    assert_eq!(
        (&terminal["captured_after_open"], &terminal["undated"]),
        (&json!(1), &json!(1))
    );
    assert_eq!(terminal["read"], json!(["fixture-worker-a", "0"]));
    assert!(terminal.get("text").is_none());
    assert_eq!(
        (&terminal["authorship"], &terminal["relevance"]),
        (&json!("unknown"), &json!("unknown"))
    );
    // The hook stamps unix seconds, the unit the opening is placed in.
    let opened = v["task_at"].as_i64().unwrap();
    let typed: i64 = db
        .query_row(
            "SELECT at FROM input_event WHERE text = 'typed after the opening'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64;
    assert!((opened..=now).contains(&typed), "{opened} {typed} {now}");
    // Earlier inputs, written at chosen times and out of time order: the latest before the
    // opening second wins over a later-written older one, of a tie the later row whatever its
    // words, and never the reading worker's input of that second.
    write("in the opening second", Some("/repo"), Some(opened));
    write("tie: first", Some("/repo"), Some(opened - 1));
    let nearest_id = write(
        "<task-notification> tie: second, pasted_content",
        Some("/repo"),
        Some(opened - 1),
    );
    write("an older request", Some("/repo"), Some(opened - 2));
    db.execute(
        "INSERT INTO input_event(session,turn,text,checkout,at) VALUES ('fixture-worker-b','t','the worker typed too','/repo',?1)",
        [opened - 1],
    )
    .unwrap();
    let v = read();
    let nearest = &v["nearest_captured_input"];
    assert_eq!(nearest["state"], "ready", "{v}");
    assert_eq!(
        nearest["text"],
        "<task-notification> tie: second, pasted_content"
    );
    assert_eq!(
        (&nearest["authorship"], &nearest["relevance"]),
        (&json!("unknown"), &json!("unknown"))
    );
    let terminal = &v["origin"]["later"]["terminal"];
    assert_eq!(terminal["captured_after_open"], 2);
    assert_eq!(terminal["read"], json!(["fixture-worker-a", nearest_id]));
    // No hook generation writes a time without a checkout; the reader still refuses to put the
    // utterance before such a row in its place.
    let unplaced = write("no checkout", None, Some(opened - 1));
    let v = read();
    unknown(&v, "checkout_missing");
    assert_eq!(
        v["origin"]["later"]["terminal"]["read"],
        json!(["fixture-worker-a", unplaced])
    );
}

#[path = "task_sources_task_test.rs"]
mod task_sources_task_test;
