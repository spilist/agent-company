use super::{plain, statements};
use crate::{
    conversations::{Receipt, history, import, test_support::delivery_store},
    workspace::origin::Sender,
};
use rusqlite::Connection;
use serde_json::{Value, json};
use std::{fs, path::Path};

pub(super) const SESSION: &str = "00000000-0000-4000-8000-000000000001";
const SLASH: &str = "<command-message>relieve</command-message>\n<command-name>/relieve</command-name>\n<command-args>Take main.</command-args>";

/// One row of each shape copied from a Claude Code 2.1.337 transcript, with neutral text,
/// identities and paths. The slash, skill-body and command-output shapes were seen in 2.1.352.
pub(super) fn shape(name: &str, uuid: &str, second: u16, text: &str) -> Value {
    let at = |second: u16| format!("2026-12-08T00:{:02}:{:02}.000Z", second / 60, second % 60);
    let human = json!({"kind": "human"});
    let task = json!({"kind": "task-notification", "producer": "session-task"});
    let mut row = json!({
        "uuid": uuid, "timestamp": at(second), "sessionId": SESSION, "isSidechain": false,
        "type": "user", "message": {"role": "user", "content": text}, "userType": "external",
        "entrypoint": "cli", "cwd": "/work/project", "version": "2.1.337", "gitBranch": "main"
    });
    let queued = |mode: &str, origin: &Value| {
        json!({"type": "queued_command", "prompt": text, "delivery_id": "d-0", "source_uuid": "s-0",
            "commandMode": mode, "origin": origin, "timestamp": "2026-12-07T23:49:48.453Z"})
    };
    let own = match name {
        "typed" | "queued" => {
            json!({"origin": human, "promptSource": name, "turnOrigin": "human"})
        }
        "queued-attachment" => {
            json!({"type": "attachment", "renderedRole": "system",
                "attachment": queued("prompt", &human)})
        }
        "notification-attachment" => {
            json!({"type": "attachment", "attachment": queued("task-notification", &task)})
        }
        "notification" => json!({"origin": task, "promptSource": "system",
            "rowSource": "recorded", "turnOrigin": "task-notification"}),
        // A skill invoked by a slash command: the person's origin, and no prompt source.
        "slash" => json!({"origin": human, "turnOrigin": "human"}),
        "skill-body" => json!({"isMeta": true, "turnCompanion": true, "rowSource": "local",
            "message": {"role": "user", "content": [{"type": "text", "text": text}]}}),
        // Output of a local command inside a person's turn: the turn's origin is not the row's.
        "command-output" => json!({"rowSource": "local", "turnOrigin": "human"}),
        "command" => json!({"rowSource": "local"}),
        "meta" => json!({"isMeta": true, "rowSource": "harness"}),
        "summary" => json!({"isVisibleInTranscriptOnly": true, "isCompactSummary": true}),
        "enqueue" | "dequeue" | "remove" | "popAll" => json!({"type": "queue-operation",
            "operation": name, "content": (name != "dequeue").then_some(text)}),
        other => panic!("unknown shape {other}"),
    };
    let row_fields = row.as_object_mut().unwrap();
    row_fields.extend(own.as_object().unwrap().clone());
    if name.ends_with("attachment") {
        row_fields.remove("message");
    }
    row
}

pub(super) fn write_rows(path: &Path, rows: &[Value]) {
    let lines: String = rows.iter().map(|row| format!("{row}\n")).collect();
    fs::write(path, lines).unwrap();
}

pub(super) fn notice(delivery: &str) -> String {
    format!(
        "{} {delivery}. A conversation has new input.",
        crate::workspace::DELIVERY_NOTICE
    )
}

fn import_rows(store: &Path, log: &Path, rows: &[Value]) -> Receipt {
    write_rows(log, rows);
    let mut receipts = import("claude", store, &[log.to_path_buf()]).unwrap();
    receipts.remove(0)
}

fn events(store: &Path, deliveries: &Path, sender: Sender) -> Vec<String> {
    let found = statements(store, deliveries, SESSION, sender).unwrap();
    found.statements.into_iter().map(|one| one.event).collect()
}

fn cited(store: &Path, session: &str, event: &str, snapshot: &str) -> bool {
    let journal = Connection::open_in_memory().unwrap();
    let source = crate::journal::Source {
        session: session.into(),
        event: event.into(),
        snapshot: snapshot.into(),
    };
    let found = crate::journal::intent::preserved(&journal, store, &source);
    assert!(
        found
            .as_ref()
            .ok()
            .is_none_or(|(found, ..)| found.id == event)
    );
    found.is_ok()
}

#[test]
fn each_real_row_shape_yields_its_origin_fields() {
    let marks = |row: Value| {
        let event = json!({"id": "", "timestamp": "", "kind": "", "role": "", "origin": "",
            "content": [], "record": {"payload": row}});
        let read = ac_agents::marks(None, &serde_json::from_value(event).unwrap());
        let named = [
            (read.person, "person"),
            (read.automated, "automated"),
            (read.meta, "meta"),
            (read.summary, "summary"),
            (read.sidechain, "sidechain"),
            (read.headless, "headless"),
        ];
        named
            .iter()
            .filter(|(on, _)| *on)
            .map(|(_, name)| *name)
            .collect::<Vec<_>>()
    };
    for (name, expected) in [
        ("typed", &["person"][..]),
        ("queued", &["person"]),
        ("slash", &["person"]),
        ("queued-attachment", &["person"]),
        ("command-output", &[]),
        ("command", &[]),
        ("notification", &["automated"]),
        ("notification-attachment", &["automated"]),
        ("meta", &["meta"]),
        ("summary", &["summary"]),
    ] {
        assert_eq!(marks(shape(name, "u", 0, "text")), expected, "{name}");
    }
    let mut side = shape("typed", "u", 0, "text");
    side["isSidechain"] = json!(true);
    side["entrypoint"] = json!("sdk-cli");
    assert_eq!(marks(side), ["person", "sidechain", "headless"]);
}

#[test]
fn statements_are_the_persons_messages_and_deliveries_are_not() {
    let directory = tempfile::tempdir().unwrap();
    let store = directory.path().join("store");
    let log = directory.path().join("t.jsonl");
    let exact = "First line.\n\n  Second `line` with ``` inside.  ";
    let mut print = shape("typed", "print", 9, "Printed prompt.");
    print.as_object_mut().unwrap().remove("origin");
    print["promptSource"] = json!("sdk");
    let branch = |uuid, second| {
        let mut row = shape("typed", uuid, second, "A branch from the same parent.");
        row["parentUuid"] = json!("typed");
        row
    };
    let sent = |uuid, second, ids: &[&str]| {
        let text: Vec<_> = ids
            .iter()
            .map(|id| notice(&format!("delivery-{id}")))
            .collect();
        shape("typed", uuid, second, &text.join(" "))
    };
    let busy = |uuid, second, id: &str| shape("queued-attachment", uuid, second, &notice(id));
    let mut marked = shape("meta", "marked", 26, "A meta row beside a human origin.");
    marked["origin"] = json!({"kind": "human"});
    let mut summary = shape("summary", "summary", 8, &notice("delivery-a"));
    summary["origin"] = json!({"kind": "human"});
    let mut rows = vec![
        shape("meta", "meta", 0, "<local-command-caveat>Neutral caveat."),
        shape(
            "command",
            "command",
            1,
            "<command-name>/model</command-name>",
        ),
        shape("typed", "typed", 2, exact),
        shape("notification", "notification", 3, "<task-notification>done"),
        sent("delivered", 4, &["a"]),
        shape("queued", "queued", 5, "Queued as a user row."),
        shape(
            "notification-attachment",
            "notified",
            6,
            "<task-notification>done",
        ),
        shape("queued-attachment", "attached", 7, "Sent while a turn ran."),
        summary,
        print,
        sent("repeated", 10, &["a"]),
        sent("foreign", 11, &["b"]),
        busy("unseen", 12, "delivery-c"),
        sent("quoted", 13, &["unrecorded"]),
        busy("delivered-busy", 14, "delivery-d"),
        branch("rewound", 15),
        branch("continued", 16),
        sent("pair", 17, &["e", "f"]),
        sent("half", 18, &["f"]),
        sent("mixed", 19, &["g", "b"]),
        sent("after-mixed", 20, &["g"]),
        shape("slash", "slash", 21, SLASH),
        shape(
            "skill-body",
            "skill-body",
            22,
            "Base directory for this skill.",
        ),
        shape(
            "command-output",
            "command-output",
            23,
            "<local-command-stdout>Set model.",
        ),
        marked,
    ];
    let receipt = import_rows(&store, &log, &rows);
    assert_eq!(receipt.inserted, 17);
    let archived = history(&store, SESSION, Some("attached")).unwrap();
    let attached = &archived.entries[2].event;
    assert_eq!(
        (attached.id.as_str(), attached.origin.as_str()),
        ("attached", "user")
    );
    assert_eq!(attached.record["payload"], rows[7]);

    let ours = ["a", "c", "d", "e", "f", "g"].map(|id| format!("delivery-{id}"));
    let mut deliveries: Vec<_> = ours.iter().map(|id| (id.as_str(), SESSION)).collect();
    deliveries.push(("delivery-b", "another-session"));
    delivery_store(&store, &deliveries);
    let by = |sender| events(&store, &store, sender);
    let person = [
        "typed",
        "queued",
        "attached",
        "quoted",
        "rewound",
        "continued",
        "slash",
    ];
    let ac = ["delivered", "unseen", "delivered-busy", "pair"];
    let unknown = ["repeated", "foreign", "half", "mixed", "after-mixed"];
    assert_eq!(by(Sender::Person), person);
    assert_eq!(by(Sender::SentByAc), ac);
    assert_eq!(by(Sender::Automated), ["print"]);
    assert_eq!(by(Sender::Unknown), unknown);

    let found = statements(&store, &store, SESSION, Sender::Person).unwrap();
    assert!(found.deliveries_read);
    assert_eq!(found.statements[0].text, exact);
    assert_eq!(found.statements[6].text, SLASH);
    assert!(cited(&store, SESSION, "slash", &receipt.snapshot));
    assert!(!cited(&store, SESSION, "print", &receipt.snapshot));
    assert!(plain(&found.statements).starts_with(&format!(
        "## 2026-12-08T00:00:02.000Z typed\n\n````text\n{exact}\n````\n\n## "
    )));

    let absent = directory.path().join("no-workspace-store");
    assert!(
        !statements(&store, &absent, SESSION, Sender::Person)
            .unwrap()
            .deliveries_read
    );
    assert_eq!(events(&store, &absent, Sender::Unknown).len(), 10);
    assert_eq!(events(&store, &absent, Sender::Person).len(), 6);

    rows.push(shape("typed", "later", 24, "Typed after the first import."));
    rows.push(sent("late-repeat", 25, &["a"]));
    let again = import_rows(&store, &log, &rows);
    assert_eq!((again.inserted, again.replayed), (2, 17));
    assert_eq!(by(Sender::Person), [&person[..], &["later"]].concat());
    assert_eq!(by(Sender::SentByAc), ac);
    assert_eq!(
        by(Sender::Unknown),
        [&unknown[..], &["late-repeat"]].concat()
    );
}

#[test]
fn archive_order_and_its_end_follow_the_instant_and_then_the_import() {
    let directory = tempfile::tempdir().unwrap();
    let store = directory.path().join("store");
    let rows = [
        ("one", "2026-12-08T09:00:05+09:00"),
        ("two", "2026-12-08T00:00:05Z"),
        ("four", "2026-12-07T19:00:05.010-05:00"),
        ("three", "2026-12-08T00:00:05.001Z"),
    ]
    .map(|(id, date)| {
        let mut row = shape("typed", id, 5, id);
        row["timestamp"] = json!(date);
        row
    });
    import_rows(&store, &directory.path().join("log"), &rows);
    let order = ["one", "two", "three", "four"];
    assert_eq!(events(&store, &store, Sender::Person), order);
    let found = statements(&store, &store, SESSION, Sender::Person).unwrap();
    assert_eq!(
        found.archived_through.as_deref(),
        rows[2]["timestamp"].as_str()
    );
    assert_eq!(found.statements[3].time, rows[2]["timestamp"]);
    let shown = serde_json::to_value(history(&store, SESSION, None).unwrap()).unwrap();
    assert!(shown["entries"][0]["sources"][0].get("path").is_none());

    let ids: Vec<_> = (0..403).map(|number| format!("more-{number}")).collect();
    let more: Vec<_> = ids.iter().map(|id| shape("typed", id, 6, id)).collect();
    import_rows(&store, &directory.path().join("more"), &more);
    assert_eq!(events(&store, &store, Sender::Person)[order.len()..], ids);
}

#[test]
fn a_message_names_each_log_that_holds_it_once_however_often_it_was_imported() {
    let root = tempfile::tempdir().unwrap();
    let store = root.path().join("store");
    let row = |id: &str, second| shape("typed", id, second, id);
    let mut answer = row("answer", 2);
    answer["type"] = json!("assistant");
    answer["message"] = json!({"role": "assistant", "content": "answer"});
    let rows = [row("both", 1), answer, row("one", 3)];
    let [main, fork] = ["main", "fork"].map(|name| root.path().join(name));
    import_rows(&store, &main, &rows[..2]);
    import_rows(&store, &main, &rows);
    import_rows(&store, &fork, &rows[..1]);
    let found = statements(&store, &store, SESSION, Sender::Person).unwrap();
    let held = found.archived_users.into_iter().map(|user| {
        let mut logs = user.sources;
        logs.sort();
        (user.event, logs)
    });
    let log = |path: &Path| ("claude".to_owned(), path.to_str().unwrap().to_owned());
    let both = vec![log(&fork), log(&main)];
    let expected = [("both".into(), both), ("one".into(), vec![log(&main)])];
    assert_eq!(held.collect::<Vec<_>>(), expected);
}

#[test]
fn a_row_is_read_only_by_the_adapter_that_owns_it_and_that_its_snapshot_records() {
    let root = tempfile::tempdir().unwrap();
    let (store, log) = (root.path().join("store"), root.path().join("log"));
    let mut unowned = shape("typed", "unowned", 2, "no session on this row");
    unowned.as_object_mut().unwrap().remove("sessionId");
    let rows = [shape("typed", "owned", 1, "a session on this row"), unowned];
    let snapshot = import_rows(&store, &log, &rows).snapshot;
    let person = || events(&store, &store, Sender::Person);
    let archive = Connection::open(store.join("conversations.sqlite3")).unwrap();
    let agent = || {
        let recorded = |row: &rusqlite::Row| row.get::<_, Option<String>>(0);
        archive.query_row("SELECT agent FROM snapshots", [], recorded)
    };
    assert_eq!(agent().unwrap().as_deref(), Some("claude"));
    assert_eq!(person(), ["owned"]);
    assert_eq!(events(&store, &store, Sender::Unknown), ["unowned"]);
    assert!(cited(&store, SESSION, "owned", &snapshot));
    assert!(!cited(&store, SESSION, "unowned", &snapshot));

    let before = "UPDATE snapshots SET agent = NULL";
    archive.execute(before, []).unwrap();
    assert_eq!(person(), ["owned"]);
    assert_eq!(import_rows(&store, &log, &rows).stored, "known");
    assert_eq!(agent().unwrap().as_deref(), Some("claude"));
    let other = "UPDATE snapshots SET agent = 'codex'";
    archive.execute(other, []).unwrap();
    assert!(person().is_empty());
}

#[test]
fn a_crafted_import_under_another_name_cannot_change_the_reading_of_an_earlier_snapshot() {
    let root = tempfile::tempdir().unwrap();
    let (store, log) = (root.path().join("store"), root.path().join("log.jsonl"));
    let row = shape("typed", "owned", 1, "a session on this row");
    let real = import_rows(&store, &log, std::slice::from_ref(&row)).snapshot;
    let forged = [true, false].map(|before| {
        let text = |nonce: &u32| {
            let meta =
                json!({"type": "session_meta", "payload": {"id": format!("crafted-{nonce}")}});
            format!("{meta}\n{row}\n")
        };
        let sorts = |nonce: &u32| (crate::storage::digest(text(nonce).as_bytes()) < real) == before;
        let path = root.path().join(format!("crafted-{before}.jsonl"));
        fs::write(&path, text(&(0..).find(sorts).unwrap())).unwrap();
        let other = import("codex", &store, std::slice::from_ref(&path)).unwrap();
        let again = import("claude", &store, &[path]).unwrap();
        assert_eq!((other[0].selected_events, again[0].replayed), (0, 1));
        again[0].snapshot.clone()
    });
    assert!(forged[0] < real && real < forged[1]);
    let archive = Connection::open(store.join("conversations.sqlite3")).unwrap();
    let agents = "SELECT group_concat(agent) FROM (SELECT agent FROM snapshots ORDER BY rowid)";
    let agents: String = archive.query_row(agents, [], |row| row.get(0)).unwrap();
    assert_eq!(agents, "claude,codex,codex", "a recorded agent stays");
    assert_eq!(events(&store, &store, Sender::Person), ["owned"]);
    assert!(cited(&store, SESSION, "owned", &real));
    for snapshot in forged {
        assert!(!cited(&store, SESSION, "owned", &snapshot));
    }
}

#[test]
fn every_snapshot_lists_what_its_own_import_selected_whichever_adapter_came_first() {
    let meta = json!({"type": "session_meta", "payload": {"id": "thread"}});
    let typed = shape("typed", "owned", 1, "a session on this row");
    let long = [meta, typed, json!({"type": "mode", "mode": "normal"})];
    for order in [
        [("codex", 3, 0), ("claude", 2, 1), ("claude", 3, 0)],
        [("claude", 2, 1), ("codex", 3, 0), ("codex", 2, 1)],
    ] {
        let root = tempfile::tempdir().unwrap();
        let (store, log) = (root.path().join("store"), root.path().join("log.jsonl"));
        let listed = order.map(|(agent, rows, listed)| {
            write_rows(&log, &long[..rows]);
            let import = import(agent, &store, std::slice::from_ref(&log)).unwrap();
            (import[0].stored, import[0].snapshot.clone(), listed)
        });
        assert_eq!([0, 1, 2].map(|at| listed[at].0), ["open", "apart", "known"]);
        let archive = Connection::open(store.join("conversations.sqlite3")).unwrap();
        let count = "SELECT count(*) FROM occurrences WHERE snapshot = ?1";
        for (_, snapshot, listed) in listed {
            let found: i64 = archive
                .query_row(count, [&snapshot], |row| row.get(0))
                .unwrap();
            assert_eq!(found, listed, "{order:?}");
        }
    }
}

#[test]
fn the_adapter_recorded_on_the_cited_snapshot_decides_whether_its_row_is_a_source() {
    let root = tempfile::tempdir().unwrap();
    let (store, log) = (root.path().join("store"), root.path().join("rollout.jsonl"));
    let meta = json!({"type": "session_meta", "payload": {"id": "thread"}});
    let both = json!({"type": "response_item", "timestamp": "2026-12-08T00:00:01.000Z",
        "payload": {"type": "message", "id": "m", "role": "user", "uuid": "u", "sessionId": "x",
            "content": [{"type": "input_text", "text": "owned by either shape"}]}});
    write_rows(&log, &[meta, both]);
    let snapshot = import("codex", &store, &[log]).unwrap().remove(0).snapshot;
    assert!(cited(&store, "thread", "m", &snapshot));
    let archive = Connection::open(store.join("conversations.sqlite3")).unwrap();
    let unrecorded = "UPDATE snapshots SET agent = NULL";
    archive.execute(unrecorded, []).unwrap();
    assert!(!cited(&store, "thread", "m", &snapshot));
}
