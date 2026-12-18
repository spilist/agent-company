use super::{
    import, markdown, read,
    test_support::{SESSION, containers, counts, message, stored, write_log},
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
    import("codex", &store, &[log]).unwrap();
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
    let receipt = import("codex", &store, std::slice::from_ref(&log)).unwrap();
    assert_eq!(receipt[0].inserted, 6);
    assert_eq!(receipt[0].deferred_bytes, 0);
    assert_eq!(stored(&store, &receipt[0].snapshot).unwrap(), bytes);
    let replay = import("codex", &store, &[log]).unwrap();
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
    let partial = import("codex", &store, std::slice::from_ref(&log)).unwrap();
    assert_eq!((partial[0].inserted, partial[0].deferred_bytes), (1, half));
    fs::OpenOptions::new()
        .append(true)
        .open(&log)
        .unwrap()
        .write_all(&next[half..])
        .unwrap();
    let unterminated = import("codex", &store, std::slice::from_ref(&log)).unwrap();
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
    let completed = import("codex", &store, &[log]).unwrap();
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
fn rewritten_source_opens_a_container_apart_and_a_shorter_one_refers_by_length() {
    let directory = tempfile::tempdir().unwrap();
    let store = directory.path().join("store");
    let log = directory.path().join("source.jsonl");
    let original = write_log(
        &log,
        &[message(1, "user", "first"), message(2, "user", "second")],
    );
    let first = import("codex", &store, std::slice::from_ref(&log)).unwrap();
    assert_eq!((first[0].stored, first[0].apart_from), ("open", None));
    let rewritten = write_log(
        &log,
        &[
            message(9, "user", "a different prefix"),
            message(3, "user", "new"),
        ],
    );
    let apart = import("codex", &store, std::slice::from_ref(&log)).unwrap();
    assert_eq!(
        (apart[0].stored, apart[0].apart_from, apart[0].added_bytes),
        ("apart", Some(first[0].container), rewritten.len() as u64)
    );
    assert_eq!(
        containers(&store),
        [
            (first[0].container, original.len() as i64, None),
            (
                apart[0].container,
                rewritten.len() as i64,
                Some(first[0].container)
            )
        ]
    );
    assert_eq!(stored(&store, &first[0].snapshot).unwrap(), original);
    assert_eq!(stored(&store, &apart[0].snapshot).unwrap(), rewritten);
    let shorter = write_log(&log, &[message(9, "user", "a different prefix")]);
    let prefix = import("codex", &store, std::slice::from_ref(&log)).unwrap();
    assert_eq!(
        (prefix[0].stored, prefix[0].container, prefix[0].added_bytes),
        ("by_length", apart[0].container, 0)
    );
    assert_eq!(stored(&store, &prefix[0].snapshot).unwrap(), shorter);
    fs::write(&log, &rewritten).unwrap();
    let known = import("codex", &store, std::slice::from_ref(&log)).unwrap();
    assert_eq!((known[0].stored, known[0].replayed), ("known", 2));
    let mut longer = rewritten.clone();
    longer.extend_from_slice(&serde_json::to_vec(&message(4, "user", "more")).unwrap());
    longer.push(b'\n');
    fs::write(&log, &longer).unwrap();
    let extended = import("codex", &store, &[log]).unwrap();
    assert_eq!(
        (
            extended[0].stored,
            extended[0].container,
            extended[0].added_bytes
        ),
        (
            "extend",
            apart[0].container,
            (longer.len() - rewritten.len()) as u64
        )
    );
    assert_eq!(stored(&store, &extended[0].snapshot).unwrap(), longer);
    assert_eq!(stored(&store, &prefix[0].snapshot).unwrap(), shorter);
    assert_eq!(containers(&store).len(), 2);
    assert_eq!(counts(&store), (5, 4, 8));
}

#[test]
fn conflicting_identity_rolls_back_new_events_and_receipts_without_rewriting_sources() {
    let directory = tempfile::tempdir().unwrap();
    let store = directory.path().join("store");
    let original = directory.path().join("original.jsonl");
    let bytes = write_log(&original, &[message(1, "user", "original")]);
    let first = import("codex", &store, &[original]).unwrap();
    let pending = directory.path().join("pending.jsonl");
    write_log(&pending, &[message(2, "user", "must roll back")]);
    let conflict = directory.path().join("conflict.jsonl");
    write_log(&conflict, &[message(1, "user", "rewritten")]);
    let error = import("codex", &store, &[pending, conflict])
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
    assert_eq!(containers(&store).len(), 1);
    assert_eq!(fs::read_dir(store.join("sources")).unwrap().count(), 1);
    assert_eq!(stored(&store, &first[0].snapshot).unwrap(), bytes);
}

#[test]
fn malformed_record_is_never_acknowledged_and_a_damaged_container_is_never_read_as_good() {
    let directory = tempfile::tempdir().unwrap();
    let store = directory.path().join("store");
    let log = directory.path().join("source.jsonl");
    let bytes = write_log(&log, &[message(1, "user", "original")]);
    let receipt = import("codex", &store, std::slice::from_ref(&log)).unwrap();
    fs::OpenOptions::new()
        .append(true)
        .open(&log)
        .unwrap()
        .write_all(b"not JSON\n")
        .unwrap();
    assert!(import("codex", &store, std::slice::from_ref(&log)).is_err());
    assert_eq!(counts(&store), (1, 1, 1));
    fs::write(&log, &bytes).unwrap();
    let container = store.join("sources").join("1.container");
    let mut damaged = bytes.clone();
    damaged[10] ^= 1;
    fs::write(&container, &damaged).unwrap();
    assert!(
        stored(&store, &receipt[0].snapshot)
            .unwrap_err()
            .to_string()
            .contains("damaged")
    );
    let source = crate::journal::Source {
        session: SESSION.into(),
        event: "message-1".into(),
        snapshot: receipt[0].snapshot.clone(),
    };
    let journal = Connection::open_in_memory().unwrap();
    assert!(
        crate::journal::intent::preserved(&journal, &store, &source)
            .unwrap_err()
            .to_string()
            .contains("damaged")
    );
    assert!(crate::journal::intent::streaming_event(&journal, &store, &source).is_err());
    fs::write(&container, &bytes[..bytes.len() - 1]).unwrap();
    assert!(stored(&store, &receipt[0].snapshot).is_err());
    fs::OpenOptions::new()
        .append(true)
        .open(&log)
        .unwrap()
        .write_all(format!("{}\n", message(2, "user", "later")).as_bytes())
        .unwrap();
    assert!(
        import("codex", &store, std::slice::from_ref(&log))
            .unwrap_err()
            .to_string()
            .contains("shorter than its record")
    );
    assert_eq!(counts(&store), (1, 1, 1));
    fs::write(&container, &bytes).unwrap();
    assert_eq!(stored(&store, &receipt[0].snapshot).unwrap(), bytes);
    assert_eq!(
        crate::journal::intent::preserved(&journal, &store, &source)
            .unwrap()
            .0
            .id,
        "message-1"
    );
    assert!(crate::journal::intent::streaming_event(&journal, &store, &source).is_ok());
    assert_eq!(import("codex", &store, &[log]).unwrap()[0].stored, "extend");
}

#[cfg(unix)]
#[test]
fn a_container_moved_behind_a_symlink_is_still_read_and_extended() {
    let directory = tempfile::tempdir().unwrap();
    let store = directory.path().join("store");
    let log = directory.path().join("source.jsonl");
    write_log(&log, &[message(1, "user", "same input")]);
    let first = import("codex", &store, std::slice::from_ref(&log)).unwrap();
    let container = store.join("sources").join("1.container");
    let target = directory.path().join("moved.container");
    fs::rename(&container, &target).unwrap();
    std::os::unix::fs::symlink(&target, &container).unwrap();
    let replay = import("codex", &store, std::slice::from_ref(&log)).unwrap();
    assert_eq!((replay[0].inserted, replay[0].replayed), (0, 1));
    let longer = write_log(
        &log,
        &[message(1, "user", "same input"), message(2, "user", "more")],
    );
    let extended = import("codex", &store, &[log]).unwrap();
    assert_eq!(extended[0].stored, "extend");
    assert!(container.is_symlink());
    assert_eq!(stored(&store, &extended[0].snapshot).unwrap(), longer);
    assert_eq!(fs::read(target).unwrap(), longer);
    assert!(stored(&store, &first[0].snapshot).is_ok());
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
                import("codex", &store, &[log]).map_err(|error| error.to_string())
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
    assert_eq!(containers(&store).len(), 1);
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
            // A system prompt source is refused even beside a human origin.
            json!({"rowSource": "recorded", "promptSource": "system", "origin": {"kind": "human"}}),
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
    let receipt = import("claude", &store, std::slice::from_ref(&log)).unwrap();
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
    assert!(cite("abcdefghij").is_err());
    // Some CLI versions write command, interrupt and teammate rows without any marker, and the
    // turn's origin alone is not one.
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
        json!({"turnOrigin": "human"}),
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
    // A skill invoked by a slash command carries the person's origin and no prompt source.
    rows.push(claude_row(
        "user",
        "slash",
        json!("<command-name>/relieve</command-name>"),
        json!({"origin": {"kind": "human"}, "turnOrigin": "human"}),
    ));
    write_rows(&log, &rows);
    let extended = import("claude", &store, std::slice::from_ref(&log)).unwrap();
    assert_eq!((extended[0].inserted, extended[0].replayed), (2, 4));
    let invoked = crate::journal::Source {
        session: "claude-session".into(),
        event: "slash".into(),
        snapshot: extended[0].snapshot.clone(),
    };
    let cited = crate::journal::intent::preserved(&journal, &store, &invoked);
    assert_eq!(cited.unwrap().0.id, "slash");
    rows[2]["message"]["content"] = json!("rewritten");
    write_rows(&log, &rows);
    let apart = import("claude", &store, std::slice::from_ref(&log)).unwrap();
    assert_eq!(
        (apart[0].stored, apart[0].apart_from, apart[0].inserted),
        ("apart", Some(extended[0].container), 0)
    );
    rows[2] = typed;
    rows.push(claude_row(
        "user",
        "other",
        json!("x"),
        json!({"sessionId": "another"}),
    ));
    write_rows(&log, &rows);
    let error = import("claude", &store, &[log]).unwrap_err().to_string();
    assert!(error.contains("only one session identity"), "{error}");
}
