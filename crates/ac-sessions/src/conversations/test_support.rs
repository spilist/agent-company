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

/// The bytes of a snapshot as the archive's reader returns them, digest checked.
pub(super) fn stored(root: &Path, digest: &str) -> super::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    super::open_snapshot(root, digest)?.verify(|chunk| {
        bytes.extend_from_slice(chunk);
        Ok(())
    })?;
    Ok(bytes)
}

pub(super) fn containers(root: &Path) -> Vec<(i64, i64, Option<i64>)> {
    let connection = Connection::open(root.join("conversations.sqlite3")).unwrap();
    let mut query = connection
        .prepare("SELECT id, length, apart_from FROM containers ORDER BY id")
        .unwrap();
    query
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap()
}

/// Writes a workspace store whose delivery table holds `(id, provider session)` rows.
pub(super) fn delivery_store(root: &Path, deliveries: &[(&str, &str)]) {
    let connection = Connection::open(root.join("journal.sqlite3")).unwrap();
    connection
        .execute_batch(concat!(
            "PRAGMA foreign_keys = OFF;",
            include_str!("../../../ac-cli/src/workspace/delivery/schema.sql"),
            include_str!("../../../ac-cli/src/workspace/delivery/overlord.sql")
        ))
        .unwrap();
    for (id, session) in deliveries {
        connection
            .execute(
                "INSERT INTO workspace_deliveries (id, thread, session, generation, document, sent_at) VALUES (?1, 'thread', 'registered', 1, ?2, 'now')",
                rusqlite::params![id, json!({"id": id, "provider_session": session}).to_string()],
            )
            .unwrap();
    }
}
