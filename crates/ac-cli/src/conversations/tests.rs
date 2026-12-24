use super::{
    Receipt, Result, history as read, import,
    test_support::{SESSION, containers, counts, message, stored, write_log},
};
use rusqlite::Connection;
use serde_json::{Value, json};
use std::{
    fs,
    path::PathBuf,
    sync::{Arc, Barrier},
};

struct Archive {
    directory: tempfile::TempDir,
    store: PathBuf,
    log: PathBuf,
}

impl Archive {
    fn new() -> Self {
        let directory = tempfile::tempdir().unwrap();
        let (store, log) = (
            directory.path().join("store"),
            directory.path().join("source.jsonl"),
        );
        Self {
            directory,
            store,
            log,
        }
    }

    fn try_import(&self, agent: &str) -> Result<Receipt> {
        Ok(import(agent, &self.store, std::slice::from_ref(&self.log))?.remove(0))
    }

    fn import(&self) -> Receipt {
        self.try_import("codex").unwrap()
    }

    fn write(&self, records: &[Value]) -> (Vec<u8>, Receipt) {
        (write_log(&self.log, records), self.import())
    }

    fn cited(&self, session: &str, event: &str, snapshot: &str) -> Option<String> {
        let source = crate::journal::Source {
            session: session.into(),
            event: event.into(),
            snapshot: snapshot.into(),
        };
        let journal = Connection::open_in_memory().unwrap();
        match crate::journal::intent::preserved(&journal, &self.store, &source) {
            Ok((found, ..)) => {
                assert_eq!(found.id, event);
                None
            }
            Err(error) => Some(error.to_string()),
        }
    }
}

#[test]
fn exact_content_short_replies_and_question_context_survive_replay() {
    let archive = Archive::new();
    let exact = "  preserve\r\n\u{00e9} and e\u{0301}\n```\n## literal heading\n  ";
    let mut records = vec![message(0, "user", "environment"), message(1, "user", exact)];
    records[0]["payload"]["internal_chat_message_metadata_passthrough"]["content_item_metadata"]
        [0]["provenance"]["type"] = json!("harness");
    let precise =
        r#"{"create_time":1796301607.7229373,"large_counter":123456789012345678901234567890}"#;
    records[1]["payload"]["provider"] = serde_json::from_str(precise).unwrap();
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
    let (bytes, receipt) = archive.write(&records);
    assert_eq!((receipt.inserted, receipt.deferred_bytes), (6, 0));
    assert_eq!(stored(&archive.store, &receipt.snapshot).unwrap(), bytes);
    let replay = archive.import();
    assert_eq!((replay.inserted, replay.replayed), (0, 6));
    assert_eq!(counts(&archive.store), (6, 1, 6));
    let conversation = read(&archive.store, SESSION, None).unwrap();
    let events: Vec<_> = conversation
        .entries
        .iter()
        .map(|entry| &entry.event)
        .collect();
    assert_eq!(events[0].origin, "harness");
    assert_eq!(events[1].content[0]["text"], exact);
    assert_eq!(events[1].record["payload"], records[1]["payload"]);
    let saved = &events[1].record["payload"]["provider"];
    assert_eq!(saved["create_time"].to_string(), "1796301607.7229373");
    assert_eq!(
        saved["large_counter"].to_string(),
        "123456789012345678901234567890"
    );
    assert_eq!(events[2].kind, "question");
    assert_eq!(events[3].content[0]["text"], "A");
    assert_eq!(events[5].content[0]["text"], "A");
    let nearby = read(&archive.store, SESSION, Some("message-3")).unwrap();
    assert_eq!(
        (
            nearby.first_event,
            nearby.total_events,
            nearby.entries.len()
        ),
        (2, 6, 5)
    );
    assert_eq!(nearby.entries[1].event.id, "question-2");
    assert!(read(&archive.store, SESSION, Some("absent")).is_err());
}

#[test]
fn incomplete_tail_is_reported_then_imported_after_the_writer_finishes() {
    let archive = Archive::new();
    let first = write_log(&archive.log, &[message(1, "user", "first")]);
    let next = format!("{}\n", message(2, "user", "second"));
    for (length, expected) in [
        (next.len() / 2, (1, 0, next.len() / 2)),
        (next.len() - 1, (0, 1, next.len() - 1)),
        (next.len(), (1, 1, 0)),
    ] {
        fs::write(&archive.log, [&first, &next.as_bytes()[..length]].concat()).unwrap();
        let receipt = archive.import();
        assert_eq!(
            (receipt.inserted, receipt.replayed, receipt.deferred_bytes),
            expected
        );
    }
    let conversation = read(&archive.store, SESSION, None).unwrap();
    assert_eq!(conversation.entries.len(), 2);
}

#[test]
fn rewritten_source_opens_a_container_apart_and_a_shorter_one_refers_by_length() {
    let archive = Archive::new();
    let [other, new, more] = [(9, "a different prefix"), (3, "new"), (4, "more")]
        .map(|(id, text)| message(id, "user", text));
    let (original, first) =
        archive.write(&[message(1, "user", "first"), message(2, "user", "second")]);
    let (rewritten, apart) = archive.write(&[other.clone(), new.clone()]);
    let (shorter, prefix) = archive.write(std::slice::from_ref(&other));
    let (_, known) = archive.write(&[other.clone(), new.clone()]);
    let (longer, extended) = archive.write(&[other, new, more]);
    let (one, two) = (first.container, apart.container);
    let added = |bytes: &[u8]| bytes.len() as u64;
    for (receipt, stored, container, added, from) in [
        (&first, "open", one, added(&original), None),
        (&apart, "apart", two, added(&rewritten), Some(one)),
        (&prefix, "by_length", two, 0, None),
        (&known, "known", two, 0, None),
        (
            &extended,
            "extend",
            two,
            added(&longer) - added(&rewritten),
            None,
        ),
    ] {
        assert_eq!(
            (
                receipt.stored,
                receipt.container,
                receipt.added_bytes,
                receipt.apart_from
            ),
            (stored, container, added, from)
        );
    }
    assert_eq!(known.replayed, 2);
    for (receipt, bytes) in [
        (first, &original),
        (apart, &rewritten),
        (prefix, &shorter),
        (extended, &longer),
    ] {
        assert_eq!(&stored(&archive.store, &receipt.snapshot).unwrap(), bytes);
    }
    let lengths = [
        (one, original.len() as i64, None),
        (two, longer.len() as i64, Some(one)),
    ];
    assert_eq!(containers(&archive.store), lengths);
    assert_eq!(counts(&archive.store), (5, 4, 8));
}

#[test]
fn conflicting_identity_rolls_back_new_events_and_receipts_without_rewriting_sources() {
    let archive = Archive::new();
    let (bytes, first) = archive.write(&[message(1, "user", "original")]);
    let [pending, conflict] = [
        ("pending", message(2, "user", "must roll back")),
        ("conflict", message(1, "user", "rewritten")),
    ]
    .map(|(name, record)| {
        let path = archive.directory.path().join(name);
        write_log(&path, &[record]);
        path
    });
    let error = import("codex", &archive.store, &[pending, conflict]).unwrap_err();
    assert!(
        error
            .to_string()
            .contains("conflicts with the preserved record")
    );
    assert_eq!(counts(&archive.store), (1, 1, 1));
    let kept = read(&archive.store, SESSION, None).unwrap().entries;
    assert_eq!(kept[0].event.content[0]["text"], "original");
    assert_eq!(containers(&archive.store).len(), 1);
    assert_eq!(
        fs::read_dir(archive.store.join("sources")).unwrap().count(),
        1
    );
    assert_eq!(stored(&archive.store, &first.snapshot).unwrap(), bytes);
}

#[test]
fn malformed_record_is_never_acknowledged_and_a_damaged_container_is_never_read_as_good() {
    let archive = Archive::new();
    let (bytes, receipt) = archive.write(&[message(1, "user", "original")]);
    let snapshot = &receipt.snapshot;
    fs::write(&archive.log, [&bytes[..], b"not JSON\n"].concat()).unwrap();
    assert!(archive.try_import("codex").is_err());
    let container = archive.store.join("sources/1.container");
    let mut damaged = bytes.clone();
    damaged[10] ^= 1;
    fs::write(&container, &damaged).unwrap();
    let error = stored(&archive.store, snapshot).unwrap_err().to_string();
    assert!(error.contains("damaged"));
    let refused = archive.cited(SESSION, "message-1", snapshot);
    assert!(refused.unwrap().contains("damaged"));
    fs::write(&container, &bytes[..bytes.len() - 1]).unwrap();
    assert!(stored(&archive.store, snapshot).is_err());
    let later = format!("{}\n", message(2, "user", "later"));
    fs::write(&archive.log, [&bytes, later.as_bytes()].concat()).unwrap();
    let error = archive.try_import("codex").unwrap_err().to_string();
    assert!(error.contains("shorter than its record"));
    assert_eq!(counts(&archive.store), (1, 1, 1));
    let moved = archive.directory.path().join("moved.container");
    fs::write(&moved, &bytes).unwrap();
    fs::remove_file(&container).unwrap();
    std::os::unix::fs::symlink(&moved, &container).unwrap();
    assert_eq!(stored(&archive.store, snapshot).unwrap(), bytes);
    assert_eq!(archive.cited(SESSION, "message-1", snapshot), None);
    let longer = fs::read(&archive.log).unwrap();
    fs::write(&archive.log, &bytes).unwrap();
    assert_eq!(archive.import().replayed, 1);
    fs::write(&archive.log, &longer).unwrap();
    let extended = archive.import();
    assert_eq!(extended.stored, "extend");
    assert!(container.is_symlink());
    assert_eq!(fs::read(moved).unwrap(), longer);
    assert_eq!(stored(&archive.store, &extended.snapshot).unwrap(), longer);
    assert_eq!(stored(&archive.store, snapshot).unwrap(), bytes);
}

#[test]
fn concurrent_imports_share_one_original_and_complete_receipts() {
    let archive = Arc::new(Archive::new());
    write_log(&archive.log, &[message(1, "user", "same input")]);
    let start = Arc::new(Barrier::new(2));
    let imports = [(); 2].map(|()| {
        let (archive, start) = (archive.clone(), start.clone());
        std::thread::spawn(move || {
            start.wait();
            archive.import().inserted
        })
    });
    let inserted: usize = imports.map(|import| import.join().unwrap()).iter().sum();
    assert_eq!(inserted, 1);
    assert_eq!(counts(&archive.store), (1, 1, 1));
    assert_eq!(containers(&archive.store).len(), 1);
}

#[test]
fn claude_transcripts_share_the_archive_with_origin_and_exact_rows() {
    let archive = Archive::new();
    let row = |kind: &str, id: &str, content: Value, extra: Value| {
        let mut row = json!({"type": kind, "uuid": id, "sessionId": "claude-session",
            "timestamp": "2026-12-08T00:00:01.000Z", "message": {"content": content}});
        row.as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        row
    };
    let text = |text: &str| json!([{"type": "text", "text": text}]);
    let hidden = json!({"type": "thinking", "thinking": "hidden"});
    let human = json!({"origin": {"kind": "human"}, "promptSource": "typed"});
    let system = json!({"promptSource": "system", "origin": {"kind": "human"}});
    let ask = json!([{"type": "tool_use", "name": "AskUserQuestion", "input": {"questions": ["which?"]}}]);
    let other_tool = json!([{"type": "tool_use", "name": "Read", "input": {}}]);
    let typed = row("user", "typed", json!("keep  the\ttabs"), human.clone());
    let write = |rows: &[Value]| {
        let lines: String = rows.iter().map(|row| format!("{row}\n")).collect();
        fs::write(&archive.log, lines).unwrap();
        archive.try_import("claude")
    };
    // Some CLI versions write command, interrupt and teammate rows unmarked; a turn origin is none.
    let mut rows = vec![
        json!({"type": "mode", "mode": "normal"}),
        row("user", "meta", json!("caveat"), json!({"isMeta": true})),
        row("user", "task", json!("<task-notification>"), system),
        typed.clone(),
        row(
            "user",
            "print",
            json!("print prompt"),
            json!({"rowSource": "local", "promptSource": "sdk"}),
        ),
        row("assistant", "thinking", json!([hidden]), json!({})),
        row(
            "assistant",
            "reply",
            json!([hidden, {"type": "text", "text": "ok"}]),
            json!({}),
        ),
        row("assistant", "ask", ask, json!({})),
        row("assistant", "tool", other_tool, json!({})),
        row(
            "user",
            "answer",
            json!([{"type": "tool_result", "content": "answer"}]),
            human.clone(),
        ),
        row(
            "assistant",
            "side",
            text("side"),
            json!({"isSidechain": true}),
        ),
        row(
            "user",
            "interrupt",
            json!("[Request interrupted by user]"),
            json!({}),
        ),
        row(
            "user",
            "command",
            json!("/compact"),
            json!({"turnOrigin": "human"}),
        ),
        row(
            "assistant",
            "error",
            text("API Error"),
            json!({"isApiErrorMessage": true}),
        ),
    ];
    let receipt = write(&rows).unwrap();
    assert_eq!(
        (
            &receipt.session[..],
            receipt.inserted,
            receipt.deferred_bytes
        ),
        ("claude-session", 4, 0)
    );
    let view = read(&archive.store, "claude-session", None).unwrap();
    let events: Vec<_> = view.entries.iter().map(|entry| &entry.event).collect();
    let seen: Vec<_> = events
        .iter()
        .map(|event| [&event.id, &event.kind, &event.origin])
        .collect();
    assert_eq!(
        seen,
        [
            ["typed", "message", "user"],
            ["print", "message", "unknown"],
            ["reply", "message", "assistant"],
            ["ask", "question", "assistant"]
        ]
    );
    assert_eq!(events[0].record["payload"], typed);
    assert_eq!(json!(events[0].content), text("keep  the\ttabs"));
    assert_eq!(json!(events[2].content), text("ok"));
    let cited = |event: &str| {
        archive
            .cited("claude-session", event, &receipt.snapshot)
            .is_none()
    };
    assert!(cited("typed") && !cited("print") && !cited("reply"));

    rows.push(row("user", "next", json!("next"), human));
    let extended = write(&rows).unwrap();
    assert_eq!((extended.inserted, extended.replayed), (1, 4));
    rows[2]["message"]["content"] = json!("rewritten");
    let apart = write(&rows).unwrap();
    assert_eq!(
        (apart.stored, apart.apart_from, apart.inserted),
        ("apart", Some(extended.container), 0)
    );
    rows.push(row(
        "user",
        "other",
        json!("x"),
        json!({"sessionId": "another"}),
    ));
    let error = write(&rows).unwrap_err().to_string();
    assert!(error.contains("only one session identity"), "{error}");
}

#[test]
fn an_earlier_store_is_shrunk_with_the_same_answers_or_refused_unchanged() {
    let archive = Archive::new();
    let records = [1, 2, 3].map(|id| message(id, "user", "text"));
    let first = archive.write(&records[..2]).1.snapshot;
    let last = archive.write(&records).1.snapshot;
    let db = Connection::open(archive.store.join("conversations.sqlite3")).unwrap();
    db.execute_batch(
        "CREATE TABLE kept AS SELECT * FROM occurrences;
         DROP VIEW occurrences;
         DROP TABLE event_lines;
         CREATE TABLE occurrences (
             snapshot TEXT NOT NULL REFERENCES snapshots(digest),
             line INTEGER NOT NULL CHECK (line > 0),
             event_sequence INTEGER NOT NULL REFERENCES events(sequence),
             PRIMARY KEY (snapshot, line)
         ) STRICT;
         CREATE INDEX event_sources ON occurrences (event_sequence);
         CREATE INDEX occurrence_exact_source ON occurrences(event_sequence, snapshot);
         INSERT INTO occurrences SELECT * FROM kept;
         DROP TABLE kept;
         PRAGMA user_version = 2;",
    )
    .unwrap();
    let remove = "DELETE FROM occurrences WHERE snapshot = ?1 AND line = 3";
    let view = || json!(read(&archive.store, SESSION, None).unwrap());
    assert_eq!(db.execute(remove, [&last]).unwrap(), 1);
    let underivable = view();
    let error = archive.try_import("codex").unwrap_err().to_string();
    assert!(error.contains("store is unchanged"), "{error}");
    assert_eq!(view(), underivable);
    db.execute(
        "INSERT INTO snapshots (digest, original_path, session_id, source_bytes, consumed_bytes, records, selected_events, agent)
         VALUES ('unstored', 'unstored.jsonl', ?1, 1, 1, 1, 1, 'codex')",
        [SESSION],
    )
    .unwrap();
    db.execute("INSERT INTO occurrences VALUES ('unstored', 1, 1)", [])
        .unwrap();
    let with_unstored = view();
    let error = archive.try_import("codex").unwrap_err().to_string();
    assert!(error.contains("store is unchanged"), "{error}");
    assert_eq!(
        db.pragma_query_value(None, "user_version", |row| row.get::<_, u32>(0))
            .unwrap(),
        2
    );
    assert_eq!(view(), with_unstored);
    db.execute("DELETE FROM occurrences WHERE snapshot = 'unstored'", [])
        .unwrap();
    db.execute("DELETE FROM snapshots WHERE digest = 'unstored'", [])
        .unwrap();
    db.execute("INSERT INTO occurrences VALUES (?1, 3, 2)", [&last])
        .unwrap();
    assert_eq!(db.execute(remove, [&first]).unwrap(), 1);
    let earlier = view();
    assert_eq!(archive.import().stored, "known");
    assert_eq!(view(), earlier);
    assert_eq!(counts(&archive.store), (3, 2, 4));
    let stored_lines: i64 = db
        .query_row("SELECT count(*) FROM event_lines", [], |row| row.get(0))
        .unwrap();
    assert_eq!(stored_lines, 3);
    let listed = view();
    let forget = "DELETE FROM event_lines WHERE line = (SELECT max(line) FROM event_lines)";
    assert_eq!(db.execute(forget, []).unwrap(), 1);
    assert_ne!(view(), listed);
    assert_eq!(archive.import().stored, "known");
    assert_eq!(view(), listed);
    for version in [1, 9] {
        db.execute_batch(&format!("PRAGMA user_version = {version}"))
            .unwrap();
        assert!(archive.try_import("codex").is_err());
        assert!(read(&archive.store, SESSION, None).is_err());
    }
}
