use super::{
    import_claude, import_codex, markdown, read,
    test_support::{SESSION, counts, message, write_log},
};
use rusqlite::Connection;
use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    path::Path,
    sync::{Arc, Barrier},
};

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

#[cfg(unix)]
#[test]
fn replay_preserves_archived_symlink_compatibility() {
    let directory = tempfile::tempdir().unwrap();
    let store = directory.path().join("store");
    let log = directory.path().join("source.jsonl");
    write_log(&log, &[message(1, "user", "same input")]);
    let first = import_codex(&store, std::slice::from_ref(&log)).unwrap();
    let original = store
        .join("sources")
        .join(format!("{}.jsonl", first[0].snapshot));
    let target = directory.path().join("backed-up.jsonl");
    fs::rename(&original, &target).unwrap();
    std::os::unix::fs::symlink(&target, &original).unwrap();
    let replay = import_codex(&store, &[log]).unwrap();
    assert_eq!((replay[0].inserted, replay[0].replayed), (0, 1));
    assert!(original.is_symlink());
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

fn claude_row(kind: &str, id: &str, content: Value, extra: Value) -> Value {
    let mut row = json!({"type": kind, "uuid": id, "sessionId": "claude-session", "timestamp": format!("2026-12-08T00:00:0{}.000Z", id.len()), "message": {"content": content}});
    for (key, value) in extra.as_object().into_iter().flatten() {
        row[key] = value.clone();
    }
    row
}

fn write_rows(path: &Path, rows: &[Value]) {
    let lines: String = rows.iter().map(|row| row.to_string() + "\n").collect();
    fs::write(path, lines).unwrap();
}

#[test]
fn claude_transcripts_share_the_archive_with_origin_and_exact_rows() {
    let directory = tempfile::tempdir().unwrap();
    let (store, log) = (
        directory.path().join("store"),
        directory.path().join("claude.jsonl"),
    );
    let typed = claude_row(
        "user",
        "a",
        json!("keep  the\ttabs"),
        json!({"origin": {"kind": "human"}, "promptSource": "typed"}),
    );
    let mut rows = vec![
        json!({"type": "mode", "mode": "normal"}),
        claude_row("user", "ab", json!("caveat"), json!({"isMeta": true})),
        claude_row(
            "user",
            "abcdefghij",
            json!("<task-notification>"),
            json!({"rowSource": "recorded", "promptSource": "system"}),
        ),
        typed.clone(),
        claude_row(
            "user",
            "abc",
            json!("print prompt"),
            json!({"rowSource": "local", "promptSource": "sdk"}),
        ),
        claude_row(
            "assistant",
            "abcd",
            json!([{"type": "thinking", "thinking": "hidden"}]),
            json!({}),
        ),
        claude_row(
            "assistant",
            "abcde",
            json!([{"type": "thinking", "thinking": "hidden"}, {"type": "text", "text": "ok"}]),
            json!({}),
        ),
        claude_row(
            "assistant",
            "abcdef",
            json!([{"type": "tool_use", "name": "AskUserQuestion", "input": {"questions": ["which?"]}}]),
            json!({}),
        ),
        claude_row(
            "user",
            "abcdefg",
            json!([{"type": "tool_result", "content": "answer"}]),
            json!({}),
        ),
        claude_row(
            "assistant",
            "abcdefgh",
            json!([{"type": "text", "text": "side"}]),
            json!({"isSidechain": true}),
        ),
    ];
    write_rows(&log, &rows);
    let receipt = import_claude(&store, std::slice::from_ref(&log)).unwrap();
    assert_eq!(
        (
            receipt[0].session.as_str(),
            receipt[0].inserted,
            receipt[0].deferred_bytes
        ),
        ("claude-session", 4, 0)
    );
    let view = read(&store, "claude-session", None).unwrap();
    assert_eq!((view.view, view.head.as_deref()), ("archive", None));
    let seen: Vec<_> = view
        .entries
        .iter()
        .map(|entry| {
            (
                entry.event.id.as_str(),
                entry.event.kind.as_str(),
                entry.event.origin.as_str(),
            )
        })
        .collect();
    assert_eq!(
        seen,
        [
            ("a", "message", "user"),
            ("abc", "message", "unknown"),
            ("abcde", "message", "assistant"),
            ("abcdef", "question", "assistant")
        ]
    );
    assert_eq!(view.entries[0].event.record["payload"], typed);
    assert_eq!(
        view.entries[0].event.content,
        [json!({"type": "text", "text": "keep  the\ttabs"})]
    );
    assert_eq!(
        view.entries[2].event.content,
        [json!({"type": "text", "text": "ok"})]
    );
    assert!(markdown(&view).contains("which?"));
    let journal = Connection::open_in_memory().unwrap();
    let cite = |event: &str| {
        let source = crate::journal::Source {
            session: "claude-session".into(),
            event: event.into(),
            snapshot: receipt[0].snapshot.clone(),
        };
        crate::journal::intent::preserved(&journal, &store, &source)
    };
    assert_eq!(cite("a").unwrap().0.id, "a");
    assert!(
        cite("abc").is_err(),
        "an unknown-origin prompt is not a person's source"
    );
    assert!(cite("abcde").is_err());
    // Some CLI versions write command, interrupt and teammate rows without any marker.
    rows.push(claude_row(
        "user",
        "abcdefghijk",
        json!("[Request interrupted by user]"),
        json!({}),
    ));
    rows.push(claude_row(
        "user",
        "abcdefghijkl",
        json!("<command-name>/compact</command-name>"),
        json!({"origin": {"kind": "human"}}),
    ));
    rows.push(claude_row(
        "assistant",
        "abcdefghijklm",
        json!([{"type": "text", "text": "API Error"}]),
        json!({"isApiErrorMessage": true}),
    ));
    rows.push(claude_row(
        "user",
        "abcdefghi",
        json!("next"),
        json!({"origin": {"kind": "human"}, "promptSource": "queued"}),
    ));
    write_rows(&log, &rows);
    let extended = import_claude(&store, std::slice::from_ref(&log)).unwrap();
    assert_eq!((extended[0].inserted, extended[0].replayed), (1, 4));
    rows[2]["message"]["content"] = json!("rewritten");
    write_rows(&log, &rows);
    assert!(import_claude(&store, std::slice::from_ref(&log)).is_err());
    rows[2] = typed;
    rows.push(claude_row(
        "user",
        "other",
        json!("x"),
        json!({"sessionId": "another"}),
    ));
    write_rows(&log, &rows);
    let error = import_claude(&store, &[log]).unwrap_err().to_string();
    assert!(error.contains("only one session identity"), "{error}");
}
