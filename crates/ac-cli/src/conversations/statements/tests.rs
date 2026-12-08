use super::{Marks, plain, statements};
use crate::{
    conversations::{claude, import_claude, read, test_support::delivery_store},
    workspace::origin::Sender,
};
use serde_json::{Value, json};
use std::fs;

const SESSION: &str = "00000000-0000-4000-8000-000000000001";

/// One row of each shape copied from a Claude Code 2.1.337 transcript, with neutral text,
/// identities and paths.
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
    let read = |name| claude::marks(&shape(name, "u", 0, "text"));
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
        claude::marks(&side),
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
    let rows = [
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
        shape("queued-attachment", "uncertain", 12, &notice("delivery-c")),
        shape("typed", "quoted", 13, &notice("delivery-unrecorded")),
        shape(
            "queued-attachment",
            "delivered-busy",
            14,
            &notice("delivery-d"),
        ),
    ];
    let lines: String = rows.iter().map(|row| row.to_string() + "\n").collect();
    fs::write(&log, lines).unwrap();
    let receipt = import_claude(&store, std::slice::from_ref(&log)).unwrap();
    assert_eq!(receipt[0].inserted, 10);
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
            ("delivery-a", SESSION, "received"),
            ("delivery-b", "another-session", "received"),
            ("delivery-c", SESSION, "uncertain"),
            ("delivery-d", SESSION, "submitted"),
        ],
    );
    let events = |sender| -> Vec<String> {
        statements(&store, &store, SESSION, sender)
            .unwrap()
            .into_iter()
            .map(|statement| statement.event)
            .collect()
    };
    assert_eq!(
        events(Sender::Person),
        ["typed", "queued", "attached", "quoted"]
    );
    assert_eq!(events(Sender::SentByAc), ["delivered", "delivered-busy"]);
    assert_eq!(events(Sender::Automated), ["print"]);
    assert_eq!(
        events(Sender::Unknown),
        ["repeated", "foreign", "uncertain"]
    );

    let person = statements(&store, &store, SESSION, Sender::Person).unwrap();
    assert_eq!(person[0].text, exact);
    assert_eq!(person[0].time, "2026-12-08T00:00:02.000Z");
    assert!(plain(&person).starts_with(&format!(
        "## 2026-12-08T00:00:02.000Z typed\n\n````text\n{exact}\n````\n\n## "
    )));

    let absent = directory.path().join("no-workspace-store");
    let unread = statements(&store, &absent, SESSION, Sender::Unknown).unwrap();
    assert_eq!(unread.len(), 6);
    let unread = statements(&store, &absent, SESSION, Sender::Person).unwrap();
    assert_eq!(unread.len(), 3);
}
