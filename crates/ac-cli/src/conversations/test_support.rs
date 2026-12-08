use rusqlite::Connection;
use serde_json::{Value, json};
use std::{fs, path::Path};

pub(super) const SESSION: &str = "test-session";

pub(super) fn message(index: usize, role: &str, text: &str) -> Value {
    json!({
        "type": "response_item",
        "timestamp": format!("2026-12-05T00:00:{index:02}.000Z"),
        "payload": {
            "type": "message", "id": format!("message-{index}"), "role": role,
            "content": [{"type": "input_text", "text": text}],
            "internal_chat_message_metadata_passthrough": {
                "content_item_metadata": [{"provenance": {"type": "user"}}]
            }
        }
    })
}

pub(super) fn write_log(path: &Path, records: &[Value]) -> Vec<u8> {
    let mut data =
        serde_json::to_string(&json!({"type": "session_meta", "payload": {"id": SESSION}}))
            .unwrap();
    data.push('\n');
    for record in records {
        data.push_str(&serde_json::to_string(record).unwrap());
        data.push('\n');
    }
    fs::write(path, &data).unwrap();
    data.into_bytes()
}

pub(super) fn counts(root: &Path) -> (i64, i64, i64) {
    let connection = Connection::open(root.join("conversations.sqlite3")).unwrap();
    connection.query_row(
        "SELECT (SELECT count(*) FROM events), (SELECT count(*) FROM snapshots), (SELECT count(*) FROM occurrences)",
        [], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
    ).unwrap()
}

/// Writes a workspace store whose delivery table holds `(id, provider session, phase)` rows.
pub(super) fn delivery_store(root: &Path, deliveries: &[(&str, &str, &str)]) {
    let connection = Connection::open(root.join("journal.sqlite3")).unwrap();
    connection
        .execute_batch(concat!(
            "PRAGMA foreign_keys = OFF;",
            include_str!("../workspace/delivery/schema.sql")
        ))
        .unwrap();
    for (id, session, phase) in deliveries {
        connection
            .execute(
                "INSERT INTO workspace_deliveries (id, thread, session, generation, document, phase) VALUES (?1, 'thread', 'registered', 1, ?2, ?3)",
                rusqlite::params![id, json!({"id": id, "provider_session": session}).to_string(), phase],
            )
            .unwrap();
    }
}
