use serde_json::{Value, json};
use std::{fs, path::Path, process::Command};

pub const SESSION: &str = "00000000-0000-4000-8000-000000000001";
pub const OTHER: &str = "00000000-0000-4000-8000-000000000002";

pub fn typed(session: &str, uuid: &str, second: u8, text: &str) -> Value {
    json!({
        "parentUuid": "00000000-0000-4000-8000-0000000000aa",
        "isSidechain": false,
        "promptId": "00000000-0000-4000-8000-0000000000bb",
        "type": "user",
        "message": {"role": "user", "content": text},
        "origin": {"kind": "human"},
        "promptSource": "typed",
        "turnOrigin": "human",
        "uuid": uuid,
        "timestamp": format!("2026-12-08T00:00:{second:02}.000Z"),
        "userType": "external",
        "entrypoint": "cli",
        "cwd": "/work/project",
        "sessionId": session,
        "version": "2.1.337",
        "gitBranch": "main"
    })
}

pub fn notice(delivery: &str) -> String {
    format!("Agent Company delivery {delivery}. A conversation has new input.")
}

pub fn write_log(path: &Path, rows: &[Value]) {
    let text: String = rows.iter().map(|row| format!("{row}\n")).collect();
    fs::write(path, text).unwrap();
}

pub fn run_import(store: &Path, log: &Path) {
    let output = Command::new(env!("CARGO_BIN_EXE_ac"))
        .args(["conversations", "import", "claude"])
        .arg(store)
        .arg(log)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

pub fn deliveries(store: &Path, rows: &[(&str, &str)]) {
    fs::create_dir_all(store).unwrap();
    let db = rusqlite::Connection::open(store.join("journal.sqlite3")).unwrap();
    db.execute_batch(
        "CREATE TABLE workspace_deliveries (
            id TEXT PRIMARY KEY, thread TEXT, session TEXT, generation INTEGER,
            document TEXT NOT NULL, sent_at TEXT
         );",
    )
    .unwrap();
    for (id, session) in rows {
        db.execute(
            "INSERT INTO workspace_deliveries (id, thread, session, generation, document, sent_at)
             VALUES (?1, 'thread', 'registered', 1, ?2, 'now')",
            rusqlite::params![
                id,
                json!({"id": id, "provider_session": session}).to_string()
            ],
        )
        .unwrap();
    }
}

pub fn state(root: &Path) -> std::path::PathBuf {
    let path = root.join("state");
    fs::create_dir_all(path.join("agent-company")).unwrap();
    path
}

pub fn open_hook(state: &Path) -> rusqlite::Connection {
    let db = rusqlite::Connection::open(state.join("agent-company/codex-inputs.sqlite3")).unwrap();
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS input_event (
            id INTEGER PRIMARY KEY, session TEXT NOT NULL, turn TEXT NOT NULL,
            text TEXT NOT NULL, provider TEXT NOT NULL DEFAULT 'codex',
            checkout TEXT, source TEXT, at INTEGER, goal TEXT, repeat_of INTEGER
         );
         CREATE TABLE IF NOT EXISTS input_gap (
            provider TEXT, session TEXT, checkout TEXT, goal TEXT, at INTEGER,
            PRIMARY KEY(provider, session, checkout, goal)
         );",
    )
    .unwrap();
    db
}

pub fn hook_row(
    state: &Path,
    session: &str,
    provider: &str,
    source: Option<&str>,
    at: Option<i64>,
    text: &str,
) {
    let db = open_hook(state);
    db.execute(
        "INSERT INTO input_event(session,turn,text,provider,source,at) VALUES (?1,'t',?2,?3,?4,?5)",
        rusqlite::params![session, text, provider, source, at],
    )
    .unwrap();
}

pub fn at(second: u8) -> i64 {
    1796688000 + i64::from(second)
}

pub fn ac(store: &Path, state: &Path, session: &str, args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_ac"))
        .args(["conversations", "statements"])
        .arg(store)
        .arg(session)
        .args(args)
        .env("HOME", state)
        .env("XDG_STATE_HOME", state)
        .env_remove("AC_CONTEXT_GOAL")
        .output()
        .unwrap()
}

pub fn status(store: &Path, state: &Path, session: &str) -> Value {
    let output = ac(
        store,
        state,
        session,
        &["--status", "--deliveries", store.to_str().unwrap()],
    );
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).unwrap()
}

pub fn events(value: &Value) -> Vec<&str> {
    value["statements"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| row["event"].as_str().unwrap())
        .collect()
}
