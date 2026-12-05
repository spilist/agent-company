use super::{import_codex, markdown, read};
use rusqlite::Connection;
use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    path::Path,
    sync::{Arc, Barrier},
};

const SESSION: &str = "test-session";

fn message(index: usize, role: &str, text: &str) -> Value {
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

fn write_log(path: &Path, records: &[Value]) -> Vec<u8> {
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

fn counts(root: &Path) -> (i64, i64, i64) {
    let connection = Connection::open(root.join("conversations.sqlite3")).unwrap();
    connection.query_row(
        "SELECT (SELECT count(*) FROM events), (SELECT count(*) FROM snapshots), (SELECT count(*) FROM occurrences)",
        [], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
    ).unwrap()
}

#[test]
fn provider_metadata_keeps_decimal_precision_beyond_a_binary_float() {
    let directory = tempfile::tempdir().unwrap();
    let store = directory.path().join("store");
    let log = directory.path().join("source.jsonl");
    let raw = concat!(
        "{\"type\":\"session_meta\",\"payload\":{\"id\":\"test-session\"}}\n",
        "{\"type\":\"response_item\",\"timestamp\":\"2026-12-05T00:00:00.000Z\",\"payload\":{",
        "\"type\":\"message\",\"id\":\"precise\",\"role\":\"user\",\"content\":[{\"type\":\"input_text\",\"text\":\"Keep exact metadata.\"}],",
        "\"create_time\":1796301607.7229373,\"large_counter\":123456789012345678901234567890}}\n"
    );
    fs::write(&log, raw).unwrap();
    import_codex(&store, &[log]).unwrap();
    let saved = &read(&store, SESSION, None).unwrap().entries[0].event.record["payload"];
    assert_eq!(saved["create_time"].to_string(), "1796301607.7229373");
    assert_eq!(
        saved["large_counter"].to_string(),
        "123456789012345678901234567890"
    );
}

#[test]
fn exact_content_short_replies_and_question_context_survive_replay_and_export() {
    let directory = tempfile::tempdir().unwrap();
    let store = directory.path().join("store");
    let log = directory.path().join("source.jsonl");
    let exact = "  preserve\r\n\u{00e9} and e\u{0301}\n```\n## literal heading\n  ";
    let mut records = vec![message(0, "user", "environment"), message(1, "user", exact)];
    records[0]["payload"]["internal_chat_message_metadata_passthrough"]["content_item_metadata"]
        [0]["provenance"]["type"] = json!("harness");
    records.push(json!({
        "type": "response_item", "timestamp": "2026-12-05T00:00:02.000Z",
        "payload": {"type": "function_call", "id": "question-2", "name": "request_user_input_async",
            "arguments": "{\"questions\":[{\"title\":\"Which option?\",\"options\":[\"A\",\"B\"]}]}"}
    }));
    records.extend([
        message(3, "user", "A"),
        message(4, "assistant", "Following that choice."),
        message(5, "user", "A"),
    ]);
    let bytes = write_log(&log, &records);
    let receipt = import_codex(&store, std::slice::from_ref(&log)).unwrap();
    assert_eq!(receipt[0].inserted, 6);
    assert_eq!(receipt[0].deferred_bytes, 0);
    assert_eq!(
        fs::read(
            store
                .join("sources")
                .join(format!("{}.jsonl", receipt[0].snapshot))
        )
        .unwrap(),
        bytes
    );
    let replay = import_codex(&store, &[log]).unwrap();
    assert_eq!((replay[0].inserted, replay[0].replayed), (0, 6));
    assert_eq!(counts(&store), (6, 1, 6));
    let conversation = read(&store, SESSION, None).unwrap();
    assert_eq!(conversation.entries[0].event.origin, "harness");
    assert_eq!(conversation.entries[1].event.content[0]["text"], exact);
    assert_eq!(
        conversation.entries[1].event.record["payload"],
        records[1]["payload"]
    );
    assert_eq!(conversation.entries[2].event.kind, "question");
    assert_eq!(conversation.entries[3].event.content[0]["text"], "A");
    assert_eq!(conversation.entries[5].event.content[0]["text"], "A");
    let nearby = read(&store, SESSION, Some("message-3")).unwrap();
    assert_eq!(
        (
            nearby.first_event,
            nearby.total_events,
            nearby.entries.len()
        ),
        (2, 6, 5)
    );
    assert_eq!(nearby.entries[1].event.id, "question-2");
    assert!(markdown(&conversation).contains(&format!("````text\n{exact}\n````")));
    assert!(read(&store, SESSION, Some("absent")).is_err());
}

#[test]
fn incomplete_tail_is_reported_then_imported_after_the_writer_finishes() {
    let directory = tempfile::tempdir().unwrap();
    let store = directory.path().join("store");
    let log = directory.path().join("source.jsonl");
    write_log(&log, &[message(1, "user", "first")]);
    let next = serde_json::to_vec(&message(2, "user", "second")).unwrap();
    let half = next.len() / 2;
    fs::OpenOptions::new()
        .append(true)
        .open(&log)
        .unwrap()
        .write_all(&next[..half])
        .unwrap();
    let partial = import_codex(&store, std::slice::from_ref(&log)).unwrap();
    assert_eq!((partial[0].inserted, partial[0].deferred_bytes), (1, half));
    fs::OpenOptions::new()
        .append(true)
        .open(&log)
        .unwrap()
        .write_all(&next[half..])
        .unwrap();
    let unterminated = import_codex(&store, std::slice::from_ref(&log)).unwrap();
    assert_eq!(
        (unterminated[0].inserted, unterminated[0].deferred_bytes),
        (0, next.len())
    );
    fs::OpenOptions::new()
        .append(true)
        .open(&log)
        .unwrap()
        .write_all(b"\n")
        .unwrap();
    let completed = import_codex(&store, &[log]).unwrap();
    assert_eq!(
        (
            completed[0].inserted,
            completed[0].replayed,
            completed[0].deferred_bytes
        ),
        (1, 1, 0)
    );
    assert_eq!(read(&store, SESSION, None).unwrap().entries.len(), 2);
}

#[test]
fn source_rewrite_or_shrink_cannot_replace_the_committed_prefix_or_advance_coverage() {
    let directory = tempfile::tempdir().unwrap();
    let store = directory.path().join("store");
    let log = directory.path().join("source.jsonl");
    let original = write_log(
        &log,
        &[message(1, "user", "first"), message(2, "user", "second")],
    );
    let first = import_codex(&store, std::slice::from_ref(&log)).unwrap();
    write_log(
        &log,
        &[
            message(9, "user", "a different prefix"),
            message(3, "user", "new"),
        ],
    );
    assert!(
        import_codex(&store, std::slice::from_ref(&log))
            .unwrap_err()
            .to_string()
            .contains("committed prefix")
    );
    write_log(&log, &[message(1, "user", "first")]);
    assert!(import_codex(&store, std::slice::from_ref(&log)).is_err());
    assert_eq!(counts(&store), (2, 1, 2));
    let connection = Connection::open(store.join("conversations.sqlite3")).unwrap();
    let head: String = connection
        .query_row("SELECT snapshot FROM source_heads", [], |row| row.get(0))
        .unwrap();
    assert_eq!(head, first[0].snapshot);
    fs::write(&log, original).unwrap();
    assert_eq!(import_codex(&store, &[log]).unwrap()[0].replayed, 2);
}

#[test]
fn conflicting_identity_rolls_back_new_events_and_receipts_without_rewriting_sources() {
    let directory = tempfile::tempdir().unwrap();
    let store = directory.path().join("store");
    let original = directory.path().join("original.jsonl");
    write_log(&original, &[message(1, "user", "original")]);
    import_codex(&store, &[original]).unwrap();
    let pending = directory.path().join("pending.jsonl");
    write_log(&pending, &[message(2, "user", "must roll back")]);
    let conflict = directory.path().join("conflict.jsonl");
    write_log(&conflict, &[message(1, "user", "rewritten")]);
    let error = import_codex(&store, &[pending, conflict])
        .unwrap_err()
        .to_string();
    assert!(error.contains("conflicts with the preserved record"));
    assert_eq!(counts(&store), (1, 1, 1));
    assert_eq!(
        read(&store, SESSION, None).unwrap().entries[0]
            .event
            .content[0]["text"],
        "original"
    );
    assert_eq!(fs::read_dir(store.join("sources")).unwrap().count(), 3);
}

#[test]
fn malformed_complete_record_and_damaged_snapshot_are_never_acknowledged() {
    let directory = tempfile::tempdir().unwrap();
    let store = directory.path().join("store");
    let log = directory.path().join("source.jsonl");
    let bytes = write_log(&log, &[message(1, "user", "original")]);
    let receipt = import_codex(&store, std::slice::from_ref(&log)).unwrap();
    fs::OpenOptions::new()
        .append(true)
        .open(&log)
        .unwrap()
        .write_all(b"not JSON\n")
        .unwrap();
    assert!(import_codex(&store, std::slice::from_ref(&log)).is_err());
    assert_eq!(counts(&store), (1, 1, 1));
    fs::write(&log, bytes).unwrap();
    let snapshot = store
        .join("sources")
        .join(format!("{}.jsonl", receipt[0].snapshot));
    fs::write(&snapshot, "damaged").unwrap();
    assert!(
        import_codex(&store, &[log])
            .unwrap_err()
            .to_string()
            .contains("damaged")
    );
    assert_eq!(fs::read_to_string(snapshot).unwrap(), "damaged");
    assert_eq!(counts(&store), (1, 1, 1));
}

#[test]
fn concurrent_imports_share_one_original_and_complete_receipts() {
    let directory = tempfile::tempdir().unwrap();
    let store = directory.path().join("store");
    let log = directory.path().join("source.jsonl");
    write_log(&log, &[message(1, "user", "same input")]);
    let start = Arc::new(Barrier::new(2));
    let handles: Vec<_> = (0..2)
        .map(|_| {
            let (store, log, start) = (store.clone(), log.clone(), start.clone());
            std::thread::spawn(move || {
                start.wait();
                import_codex(&store, &[log]).map_err(|error| error.to_string())
            })
        })
        .collect();
    let receipts: Vec<_> = handles
        .into_iter()
        .map(|handle| handle.join().unwrap().unwrap())
        .collect();
    assert_eq!(
        receipts
            .iter()
            .map(|batch| batch[0].inserted)
            .sum::<usize>(),
        1
    );
    assert_eq!(counts(&store), (1, 1, 1));
}
