use super::{plain, statements};
use crate::{
    conversations::{import, read, test_support::delivery_store},
    workspace::origin::Sender,
};
use ac_agents::Marks;
use serde_json::{Value, json};
use std::fs;

const SESSION: &str = "00000000-0000-4000-8000-000000000001";
const SLASH: &str = "<command-message>relieve</command-message>\n<command-name>/relieve</command-name>\n<command-args>Take main.</command-args>";

/// One row of each shape copied from a Claude Code 2.1.337 transcript, with neutral text,
/// identities and paths. The slash, skill-body and command-output shapes were seen in 2.1.352.
fn shape(name: &str, uuid: &str, second: u8, text: &str) -> Value {
    let mut row = match name {
        "typed" | "queued" => json!({
            "parentUuid": "00000000-0000-4000-8000-0000000000aa", "isSidechain": false,
            "promptId": "00000000-0000-4000-8000-0000000000bb", "type": "user",
            "message": {"role": "user", "content": text},
            "permissionMode": "bypassPermissions", "origin": {"kind": "human"},
            "promptSource": name, "turnOrigin": "human",
            "turnPromptId": "00000000-0000-4000-8000-0000000000bb",
            "turnPosition": {"promptIndex": 8, "turnIndex": 14}, "slug": "neutral-slug"
        }),
        "queued-attachment" => json!({
            "parentUuid": "00000000-0000-4000-8000-0000000000aa", "isSidechain": false,
            "attachment": {"type": "queued_command", "prompt": text,
                "source_uuid": "00000000-0000-4000-8000-0000000000cc",
                "delivery_id": "00000000-0000-4000-8000-0000000000dd",
                "commandMode": "prompt", "origin": {"kind": "human"},
                "timestamp": "2026-12-08T12:20:46.634Z", "humanTurn": true},
            "type": "attachment", "rendered": [{"content": "The user sent a message."}],
            "renderedRole": "system", "session_id": SESSION, "slug": "neutral-slug"
        }),
        "notification-attachment" => json!({
            "parentUuid": "00000000-0000-4000-8000-0000000000aa", "isSidechain": false,
            "attachment": {"type": "queued_command", "prompt": text,
                "source_uuid": "00000000-0000-4000-8000-0000000000cc",
                "delivery_id": "00000000-0000-4000-8000-0000000000dd",
                "commandMode": "task-notification",
                "origin": {"kind": "task-notification", "producer": "session-task"},
                "rowSource": "recorded", "runId": "0aaaaaaaa-00000000",
                "timestamp": "2026-12-07T23:49:48.453Z",
                "usage": {"totalTokens": 1, "toolUses": 1, "durationMs": 1}},
            "type": "attachment", "rendered": [{"content": "A task finished."}],
            "renderedInHumanTurn": [{"content": "A task finished."}],
            "renderedRole": "system", "session_id": SESSION
        }),
        "notification" => json!({
            "parentUuid": "00000000-0000-4000-8000-0000000000aa", "isSidechain": false,
            "promptId": "00000000-0000-4000-8000-0000000000bb", "type": "user",
            "message": {"role": "user", "content": text},
            "permissionMode": "bypassPermissions",
            "origin": {"kind": "task-notification", "producer": "session-task",
                "runId": "0aaaaaaaa-00000000"},
            "promptSource": "system", "rowSource": "recorded", "queueSkipAttachments": true,
            "sentAtMs": 1796691677787u64, "turnOrigin": "task-notification",
            "turnPromptId": "00000000-0000-4000-8000-0000000000bb",
            "turnPosition": {"promptIndex": 8, "turnIndex": 14}, "slug": "neutral-slug"
        }),
        // A skill invoked by a slash command: the person's origin, and no prompt source.
        "slash" => json!({
            "parentUuid": "00000000-0000-4000-8000-0000000000aa", "isSidechain": false,
            "promptId": "00000000-0000-4000-8000-0000000000bb", "type": "user",
            "message": {"role": "user", "content": text},
            "origin": {"kind": "human"}, "turnOrigin": "human",
            "turnPromptId": "00000000-0000-4000-8000-0000000000bb",
            "turnPosition": {"promptIndex": 1, "turnIndex": 1}
        }),
        "skill-body" => json!({
            "parentUuid": "00000000-0000-4000-8000-0000000000aa", "isSidechain": false,
            "promptId": "00000000-0000-4000-8000-0000000000bb", "type": "user",
            "message": {"role": "user", "content": [{"type": "text", "text": text}]},
            "isMeta": true, "turnCompanion": true, "rowSource": "local"
        }),
        // Output of a local command inside a person's turn: the turn's origin is not the row's.
        "command-output" => json!({
            "parentUuid": "00000000-0000-4000-8000-0000000000aa", "isSidechain": false,
            "promptId": "00000000-0000-4000-8000-0000000000bb", "type": "user",
            "message": {"role": "user", "content": text}, "rowSource": "local",
            "turnOrigin": "human"
        }),
        "command" => json!({
            "parentUuid": "00000000-0000-4000-8000-0000000000aa", "isSidechain": false,
            "promptId": "00000000-0000-4000-8000-0000000000bb", "type": "user",
            "message": {"role": "user", "content": text}, "rowSource": "local"
        }),
        "meta" => json!({
            "parentUuid": null, "isSidechain": false,
            "promptId": "00000000-0000-4000-8000-0000000000bb", "type": "user",
            "message": {"role": "user", "content": text}, "isMeta": true,
            "rowSource": "harness"
        }),
        "summary" => json!({
            "parentUuid": "00000000-0000-4000-8000-0000000000aa", "isSidechain": false,
            "promptId": "00000000-0000-4000-8000-0000000000bb", "type": "user",
            "message": {"role": "user", "content": text},
            "isVisibleInTranscriptOnly": true, "isCompactSummary": true,
            "turnPosition": {"promptIndex": 12, "turnIndex": 27}, "slug": "neutral-slug"
        }),
        other => panic!("unknown shape {other}"),
    };
    for (key, value) in [
        ("uuid", json!(uuid)),
        (
            "timestamp",
            json!(format!("2026-12-08T00:00:{second:02}.000Z")),
        ),
        ("userType", json!("external")),
        ("entrypoint", json!("cli")),
        ("cwd", json!("/work/project")),
        ("sessionId", json!(SESSION)),
        ("version", json!("2.1.337")),
        ("gitBranch", json!("main")),
    ] {
        row[key] = value;
    }
    row
}

fn notice(delivery: &str) -> String {
    format!(
        "{} {delivery}. A conversation has new input.",
        crate::workspace::DELIVERY_NOTICE
    )
}

#[test]
fn each_real_row_shape_yields_its_origin_fields() {
    let marks = |row: Value| {
        let event = json!({"id": "", "timestamp": "", "kind": "", "role": "", "origin": "",
            "content": [], "record": {"payload": row}});
        ac_agents::marks(None, &serde_json::from_value(event).unwrap())
    };
    let read = |name| marks(shape(name, "u", 0, "text"));
    let person = Marks {
        person: true,
        ..Marks::default()
    };
    let automated = Marks {
        automated: true,
        ..Marks::default()
    };
    assert_eq!(read("typed"), person);
    assert_eq!(read("queued"), person);
    // The turn's origin on command output is not the row's.
    assert_eq!(read("command-output"), Marks::default());
    assert_eq!(read("queued-attachment"), person);
    assert_eq!(read("notification"), automated);
    assert_eq!(read("notification-attachment"), automated);
    assert_eq!(read("command"), Marks::default());
    assert_eq!(
        read("meta"),
        Marks {
            meta: true,
            ..Marks::default()
        }
    );
    assert_eq!(
        read("summary"),
        Marks {
            summary: true,
            ..Marks::default()
        }
    );
    let mut side = shape("typed", "u", 0, "text");
    side["isSidechain"] = json!(true);
    side["entrypoint"] = json!("sdk-cli");
    assert_eq!(
        marks(side),
        Marks {
            person: true,
            sidechain: true,
            headless: true,
            ..Marks::default()
        }
    );
}

#[test]
fn statements_are_the_persons_messages_and_deliveries_are_not() {
    let directory = tempfile::tempdir().unwrap();
    let (store, log) = (
        directory.path().join("store"),
        directory.path().join("t.jsonl"),
    );
    let exact = "First line.\n\n  Second `line` with ``` inside.  ";
    let mut print = shape("typed", "print", 9, "Printed prompt.");
    print.as_object_mut().unwrap().remove("origin");
    print["promptSource"] = json!("sdk");
    let on_branch = |uuid, second| {
        let mut row = shape("typed", uuid, second, "A branch from the same parent.");
        row["parentUuid"] = json!("typed");
        row
    };
    let both = |first, second| format!("{} {}", notice(first), notice(second));
    // No such row was seen; it holds that a human origin does not carry a meta row in.
    let mut marked = shape("meta", "marked", 26, "A meta row beside a human origin.");
    marked["origin"] = json!({"kind": "human"});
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
        shape("typed", "delivered", 4, &notice("delivery-a")),
        shape("queued", "queued", 5, "Queued as a user row."),
        shape(
            "notification-attachment",
            "notified",
            6,
            "<task-notification>done",
        ),
        shape("queued-attachment", "attached", 7, "Sent while a turn ran."),
        shape("summary", "summary", 8, &notice("delivery-a")),
        print,
        shape("typed", "repeated", 10, &notice("delivery-a")),
        shape("typed", "foreign", 11, &notice("delivery-b")),
        shape("queued-attachment", "unseen", 12, &notice("delivery-c")),
        shape("typed", "quoted", 13, &notice("delivery-unrecorded")),
        shape(
            "queued-attachment",
            "delivered-busy",
            14,
            &notice("delivery-d"),
        ),
        on_branch("rewound", 15),
        on_branch("continued", 16),
        shape("typed", "pair", 17, &both("delivery-e", "delivery-f")),
        shape("typed", "half", 18, &notice("delivery-f")),
        shape("typed", "mixed", 19, &both("delivery-g", "delivery-b")),
        shape("typed", "after-mixed", 20, &notice("delivery-g")),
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
            "<local-command-stdout>Set model.</local-command-stdout>",
        ),
        marked,
    ];
    let write = |rows: &[Value]| {
        let lines: String = rows.iter().map(|row| row.to_string() + "\n").collect();
        fs::write(&log, lines).unwrap();
    };
    write(&rows);
    let receipt = import("claude", &store, std::slice::from_ref(&log)).unwrap();
    assert_eq!(receipt[0].inserted, 17);
    let archived = read(&store, SESSION, Some("attached")).unwrap();
    let attached = &archived.entries[2].event;
    assert_eq!(
        (attached.id.as_str(), attached.origin.as_str()),
        ("attached", "user")
    );
    assert_eq!(attached.record["payload"], rows[7]);

    delivery_store(
        &store,
        &[
            ("delivery-a", SESSION),
            ("delivery-b", "another-session"),
            ("delivery-c", SESSION),
            ("delivery-d", SESSION),
            ("delivery-e", SESSION),
            ("delivery-f", SESSION),
            ("delivery-g", SESSION),
        ],
    );
    let events = |sender| -> Vec<String> {
        statements(&store, &store, SESSION, sender)
            .unwrap()
            .statements
            .into_iter()
            .map(|statement| statement.event)
            .collect()
    };
    let person = [
        "typed",
        "queued",
        "attached",
        "quoted",
        "rewound",
        "continued",
        "slash",
    ];
    let sent = ["delivered", "unseen", "delivered-busy", "pair"];
    let unknown = ["repeated", "foreign", "half", "mixed", "after-mixed"];
    assert_eq!(events(Sender::Person), person);
    assert_eq!(events(Sender::SentByAc), sent);
    assert_eq!(events(Sender::Automated), ["print"]);
    assert_eq!(events(Sender::Unknown), unknown);

    let found = statements(&store, &store, SESSION, Sender::Person).unwrap();
    assert!(found.deliveries_read);
    assert_eq!(found.statements[0].text, exact);
    assert_eq!(found.statements[0].time, "2026-12-08T00:00:02.000Z");
    assert_eq!(found.statements[6].text, SLASH);
    let invoked = crate::journal::Source {
        session: SESSION.into(),
        event: "slash".into(),
        snapshot: receipt[0].snapshot.clone(),
    };
    let journal = rusqlite::Connection::open_in_memory().unwrap();
    let cited = crate::journal::intent::preserved(&journal, &store, &invoked);
    assert_eq!(cited.unwrap().0.id, "slash");
    assert!(plain(&found.statements).starts_with(&format!(
        "## 2026-12-08T00:00:02.000Z typed\n\n````text\n{exact}\n````\n\n## "
    )));

    let absent = directory.path().join("no-workspace-store");
    let unread = statements(&store, &absent, SESSION, Sender::Unknown).unwrap();
    assert!(!unread.deliveries_read);
    assert_eq!(unread.statements.len(), 10);
    let unread = statements(&store, &absent, SESSION, Sender::Person).unwrap();
    assert_eq!(unread.statements.len(), 6);

    rows.push(shape("typed", "later", 24, "Typed after the first import."));
    rows.push(shape("typed", "late-repeat", 25, &notice("delivery-a")));
    write(&rows);
    let again = import("claude", &store, std::slice::from_ref(&log)).unwrap();
    assert_eq!((again[0].inserted, again[0].replayed), (2, 17));
    assert_eq!(events(Sender::Person), [&person[..], &["later"]].concat());
    assert_eq!(events(Sender::SentByAc), sent);
    assert_eq!(
        events(Sender::Unknown),
        [&unknown[..], &["late-repeat"]].concat()
    );
}

#[test]
fn a_row_no_adapter_owns_is_never_a_person_or_a_source() {
    let directory = tempfile::tempdir().unwrap();
    let (store, log) = (directory.path().join("store"), directory.path().join("log"));
    let mut unowned = shape("typed", "unowned", 2, "no session on this row");
    unowned.as_object_mut().unwrap().remove("sessionId");
    let rows = [shape("typed", "owned", 1, "a session on this row"), unowned];
    let lines: String = rows.iter().map(|row| row.to_string() + "\n").collect();
    fs::write(&log, lines).unwrap();
    let receipt = import("claude", &store, std::slice::from_ref(&log)).unwrap();
    assert_eq!(receipt[0].inserted, 2);
    let sent = |sender| {
        let found = statements(&store, &store, SESSION, sender)
            .unwrap()
            .statements;
        found.into_iter().map(|one| one.event).collect::<Vec<_>>()
    };
    assert_eq!(sent(Sender::Person), ["owned"]);
    assert_eq!(sent(Sender::Unknown), ["unowned"]);
    let journal = rusqlite::Connection::open_in_memory().unwrap();
    let cite = |event: &str| {
        let (session, snapshot) = (SESSION.into(), receipt[0].snapshot.clone());
        let source = crate::journal::Source {
            session,
            event: event.into(),
            snapshot,
        };
        crate::journal::intent::preserved(&journal, &store, &source).map(|found| found.0.id)
    };
    assert_eq!(cite("owned").unwrap(), "owned");
    assert!(cite("unowned").is_err());
}

#[test]
fn a_recorded_adapter_reads_its_own_record_back_and_another_adapter_does_not() {
    let root = tempfile::tempdir().unwrap();
    let log = root.path().join("transcript.jsonl");
    let row = shape("typed", "owned", 1, "a session on this row");
    fs::write(&log, row.to_string() + "\n").unwrap();
    let import = || import("claude", root.path(), std::slice::from_ref(&log)).unwrap();
    let snapshot = import().remove(0).snapshot;
    let person = || {
        let found = statements(root.path(), root.path(), SESSION, Sender::Person).unwrap();
        found.statements.len()
    };
    let journal = rusqlite::Connection::open_in_memory().unwrap();
    let source = crate::journal::Source {
        session: SESSION.into(),
        event: "owned".into(),
        snapshot,
    };
    let exact = || crate::journal::intent::streaming_event(&journal, root.path(), &source);
    let archive = rusqlite::Connection::open(root.path().join("conversations.sqlite3")).unwrap();
    let agent = || {
        let recorded = |row: &rusqlite::Row| row.get::<_, Option<String>>(0);
        archive.query_row("SELECT agent FROM snapshots", [], recorded)
    };
    assert_eq!(agent().unwrap().as_deref(), Some("claude"));
    assert_eq!((person(), exact().unwrap().id.as_str()), (1, "owned"));
    let before = "ALTER TABLE snapshots DROP COLUMN agent";
    archive.execute(before, []).unwrap();
    assert!(person() == 1 && exact().is_err());
    assert_eq!(import()[0].stored, "known");
    assert_eq!(agent().unwrap().as_deref(), Some("claude"));
    assert!(exact().is_ok());
    let other = "UPDATE snapshots SET agent = 'codex'";
    archive.execute(other, []).unwrap();
    assert!(person() == 0 && exact().is_err());
}

#[test]
fn a_crafted_import_under_another_name_cannot_change_the_reading_of_an_earlier_snapshot() {
    let root = tempfile::tempdir().unwrap();
    let (store, log) = (root.path().join("store"), root.path().join("log.jsonl"));
    let row = shape("typed", "owned", 1, "a session on this row").to_string();
    fs::write(&log, format!("{row}\n")).unwrap();
    let first = import("claude", &store, std::slice::from_ref(&log)).unwrap();
    let real = &first[0].snapshot;
    let crafted = |before: bool| {
        let text = |nonce: &u32| {
            let meta =
                json!({"type": "session_meta", "payload": {"id": format!("crafted-{nonce}")}});
            format!("{meta}\n{row}\n")
        };
        let sorts =
            |nonce: &u32| (crate::storage::digest(text(nonce).as_bytes()) < *real) == before;
        let path = root.path().join(format!("crafted-{before}.jsonl"));
        fs::write(&path, text(&(0..).find(sorts).unwrap())).unwrap();
        let other = import("codex", &store, std::slice::from_ref(&path)).unwrap();
        let again = import("claude", &store, &[path]).unwrap();
        assert_eq!((other[0].selected_events, again[0].replayed), (0, 1));
        again[0].snapshot.clone()
    };
    let forged = [crafted(true), crafted(false)];
    assert!(forged[0] < *real && *real < forged[1]);
    let archive = rusqlite::Connection::open(store.join("conversations.sqlite3")).unwrap();
    let agents = "SELECT group_concat(agent) FROM (SELECT agent FROM snapshots ORDER BY rowid)";
    let agents: String = archive.query_row(agents, [], |row| row.get(0)).unwrap();
    assert_eq!(agents, "claude,codex,codex", "a recorded agent stays");
    let found = statements(&store, &store, SESSION, Sender::Person).unwrap();
    assert_eq!(found.statements.len(), 1);
    let cited = |snapshot: &str| cited(&store, SESSION, "owned", snapshot);
    assert_eq!(cited(real), (true, true));
    assert_eq!(cited(&forged[0]), (false, false));
    assert_eq!(cited(&forged[1]), (false, false));
}

fn cited(store: &std::path::Path, session: &str, event: &str, snapshot: &str) -> (bool, bool) {
    let journal = rusqlite::Connection::open_in_memory().unwrap();
    let source = crate::journal::Source {
        session: session.into(),
        event: event.into(),
        snapshot: snapshot.into(),
    };
    let context = crate::journal::intent::preserved(&journal, store, &source).is_ok();
    let exact = crate::journal::intent::streaming_event(&journal, store, &source).is_ok();
    (context, exact)
}

#[test]
fn the_adapter_recorded_on_the_cited_snapshot_decides_whether_its_row_is_a_source() {
    let root = tempfile::tempdir().unwrap();
    let (store, log) = (root.path().join("store"), root.path().join("rollout.jsonl"));
    let meta = json!({"type": "session_meta", "payload": {"id": "thread"}});
    let both = json!({"type": "response_item", "timestamp": "2026-12-08T00:00:01.000Z",
        "payload": {"type": "message", "id": "m", "role": "user", "uuid": "u", "sessionId": "x",
            "content": [{"type": "input_text", "text": "owned by either shape"}]}});
    fs::write(&log, format!("{meta}\n{both}\n")).unwrap();
    let snapshot = import("codex", &store, &[log]).unwrap().remove(0).snapshot;
    let cited = || cited(&store, "thread", "m", &snapshot);
    assert_eq!(cited(), (true, true));
    let archive = rusqlite::Connection::open(store.join("conversations.sqlite3")).unwrap();
    let unrecorded = "UPDATE snapshots SET agent = NULL";
    archive.execute(unrecorded, []).unwrap();
    assert_eq!(cited(), (false, false));
}
