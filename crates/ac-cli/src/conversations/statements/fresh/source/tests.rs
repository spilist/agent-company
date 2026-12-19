use super::*;
use serde_json::json;
use std::fs;

fn write_log(path: &Path, rows: &[serde_json::Value]) {
    let text: String = rows.iter().map(|row| format!("{row}\n")).collect();
    fs::write(path, text).unwrap();
}

fn typed(session: &str, uuid: &str, second: u8, text: &str) -> serde_json::Value {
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

#[test]
fn changed_source_or_archive_head_is_not_current() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    let log = root.join("main.jsonl");
    write_log(&log, &[typed("s", "a-1", 1, "First.")]);
    let (state, verified) = catch_up(root, "claude", log.to_str().unwrap(), "s");
    assert!(state.error.is_none(), "{:?}", state.error);
    let verified = verified.unwrap();
    write_log(
        &log,
        &[
            typed("s", "a-1", 1, "First."),
            typed("s", "a-2", 2, "Second."),
        ],
    );
    let error = still_current(root, "s", &verified).unwrap_err();
    assert!(
        error.contains("source") && error.contains("changed"),
        "{error}"
    );
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    let log = root.join("main.jsonl");
    write_log(&log, &[typed("s", "a-1", 1, "First.")]);
    let (state, verified) = catch_up(root, "claude", log.to_str().unwrap(), "s");
    assert!(state.error.is_none(), "{:?}", state.error);
    let verified = verified.unwrap();
    let db = rusqlite::Connection::open(root.join("conversations.sqlite3")).unwrap();
    db.execute("UPDATE snapshots SET consumed_bytes = 0", [])
        .unwrap();
    let error = still_current(root, "s", &verified).unwrap_err();
    assert!(error.contains("archive source head changed"), "{error}");
}
