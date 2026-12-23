#[path = "../testing/executable.rs"]
mod executable;

use serde_json::{Value, json};
use std::{
    fs,
    path::Path,
    process::{Command, Output},
};

#[cfg(unix)]
#[test]
fn lost_receipt_after_commit_is_reported_and_retry_recovers_without_duplicate() {
    use std::{
        os::{fd::OwnedFd, unix::net::UnixStream},
        process::Stdio,
    };

    let directory = tempfile::tempdir().unwrap();
    let store = directory.path().join("store");
    let log = directory
        .path()
        .join("rollout-2026-12-05T00-00-00-lost-receipt.jsonl");
    let data = concat!(
        "{\"type\":\"session_meta\",\"ordinal\":0,\"payload\":{\"id\":\"lost-receipt\",\"history_mode\":\"paginated\"}}\n",
        "{\"type\":\"response_item\",\"ordinal\":1,\"timestamp\":\"2026-12-05T00:00:00Z\",\"payload\":{\"type\":\"message\",\"role\":\"user\",\"id\":\"request\",\"content\":[{\"type\":\"input_text\",\"text\":\"Preserve before acknowledging.\"}]}}\n"
    );
    fs::write(&log, data).unwrap();
    for (operation, expected) in [("import", None), ("select", Some("none"))] {
        let command = || {
            let mut command = Command::new(env!("CARGO_BIN_EXE_ac"));
            command.args(["conversations", operation, "codex"]);
            command.arg(&store).args(expected).arg(&log);
            command
        };
        let (reader, writer) = UnixStream::pair().unwrap();
        drop(reader);
        let result = command()
            .stdout(Stdio::from(OwnedFd::from(writer)))
            .output()
            .unwrap();
        assert_eq!(result.status.code(), Some(2));
        assert!(String::from_utf8_lossy(&result.stderr).contains("import committed"));
        let retry = command().output().unwrap();
        assert!(retry.status.success());
        let output: Value = serde_json::from_slice(&retry.stdout).unwrap();
        let receipts = output.get("imports").unwrap_or(&output);
        assert_eq!(receipts[0]["inserted"], 0);
        assert_eq!(receipts[0]["replayed"], 1);
    }
}

fn rows_digest(store: &Path) -> String {
    use sha2::{Digest, Sha256};
    let db = rusqlite::Connection::open(store.join("conversations.sqlite3")).unwrap();
    let query = "SELECT group_concat(event_json, char(10) ORDER BY sequence) FROM events";
    let rows: String = db.query_row(query, [], |row| row.get(0)).unwrap();
    let digest = Sha256::digest(rows);
    digest.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn archive(
    root: &Path,
    agent: &str,
    rows: &[Value],
    digest: &str,
) -> impl Fn(&[&str]) -> Output + use<> {
    let (store, log) = (root.join("store"), root.join("log.jsonl"));
    let text: String = rows.iter().map(|row| format!("{row}\n")).collect();
    fs::write(&log, text).unwrap();
    let ac = move |args: &[&str]| {
        let mut command = Command::new(env!("CARGO_BIN_EXE_ac"));
        command.arg("conversations").arg(args[0]);
        command.arg(&store).args(&args[1..]).output().unwrap()
    };
    let imported = ac(&[&format!("import-{agent}"), log.to_str().unwrap()]);
    assert!(imported.status.success());
    assert_eq!(rows_digest(&root.join("store")), digest);
    ac
}

#[test]
fn imported_conversation_is_available_through_cli_context_and_markdown_views() {
    let directory = tempfile::tempdir().unwrap();
    let records = [
        json!({"type": "session_meta", "payload": {"id": "cli-session"}}),
        json!({"type": "response_item", "timestamp": "2026-12-05T00:00:00.000Z", "payload": {
            "type": "message", "role": "user", "id": "original-request", "content": [{"type": "input_text", "text": "Keep this exact request."}]
        }}),
    ];
    let digest = "fb9165b621be073aec1df1d1487d7c2c8a88c4c180e4a8b8703fea1c1db720bd";
    let ac = archive(directory.path(), "codex", &records, digest);
    let viewed = ac(&["show", "cli-session", "original-request"]);
    assert!(viewed.status.success());
    let conversation: Value = serde_json::from_slice(&viewed.stdout).unwrap();
    let event = &conversation["entries"][0]["event"];
    assert_eq!(event["content"][0]["text"], "Keep this exact request.");
    assert_eq!(event["origin"], "unknown");
    let rendered = String::from_utf8(ac(&["export", "cli-session"]).stdout).unwrap();
    assert!(rendered.contains("Keep this exact request."));
    assert!(ac(&["export", "cli-session"]).status.success());
    assert_eq!(ac(&["show", "absent-session"]).status.code(), Some(2));
}

#[test]
fn statements_prints_only_the_persons_messages_from_the_archive() {
    let directory = tempfile::tempdir().unwrap();
    let row = |kind: &str, id: &str, second: u8, extra: Value| {
        let mut row = json!({"type": kind, "uuid": id, "sessionId": "statement-session", "timestamp": format!("2026-12-08T00:00:0{second}.000Z"), "isSidechain": false});
        for (key, value) in extra.as_object().unwrap() {
            row[key] = value.clone();
        }
        row
    };
    let human = json!({"kind": "human"});
    let sent = "Agent Company delivery delivery-1. Read it.";
    let rows = [
        row(
            "user",
            "typed",
            1,
            json!({"message": {"content": "Typed\nexactly."}, "origin": human, "promptSource": "typed"}),
        ),
        row(
            "assistant",
            "reply",
            2,
            json!({"message": {"content": [{"type": "text", "text": "Working."}]}}),
        ),
        row(
            "attachment",
            "queued",
            3,
            json!({"attachment": {"type": "queued_command", "prompt": "Sent meanwhile.", "commandMode": "prompt", "origin": human}}),
        ),
        row(
            "attachment",
            "notice",
            4,
            json!({"attachment": {"type": "queued_command", "prompt": "<task-notification>", "commandMode": "task-notification", "origin": {"kind": "task-notification"}}}),
        ),
        row(
            "user",
            "delivery",
            5,
            json!({"message": {"content": sent}, "origin": human, "promptSource": "typed"}),
        ),
    ];
    let digest = "f29712f460017b05090ab77d4f34524a0236cd3800f0c2f154eef3554f63129b";
    let ac = archive(directory.path(), "claude", &rows, digest);
    let unverified = ac(&["statements", "statement-session"]);
    assert!(unverified.status.success());
    assert!(String::from_utf8_lossy(&unverified.stderr).contains("No delivery table was read"));
    assert_eq!(
        String::from_utf8(unverified.stdout).unwrap(),
        "## 2026-12-08T00:00:01.000Z typed\n\n```text\nTyped\nexactly.\n```\n\n## 2026-12-08T00:00:03.000Z queued\n\n```text\nSent meanwhile.\n```\n\n"
    );
    for action in ["show", "history"] {
        let all = ac(&[action, "statement-session"]);
        assert!(all.status.success());
        let all: Value = serde_json::from_slice(&all.stdout).unwrap();
        let entries = all["entries"].as_array().unwrap().iter();
        let ids: Vec<_> = entries.map(|entry| &entry["event"]["id"]).collect();
        assert_eq!(ids, ["typed", "reply", "queued", "delivery"]);
    }
    let db = rusqlite::Connection::open(directory.path().join("journal.sqlite3")).unwrap();
    db.execute_batch("CREATE TABLE workspace_deliveries (id TEXT PRIMARY KEY, document TEXT NOT NULL); INSERT INTO workspace_deliveries VALUES ('delivery-1', '{\"provider_session\":\"statement-session\"}');").unwrap();
    let delivery = json!([{"time": "2026-12-08T00:00:05.000Z", "event": "delivery", "text": sent}]);
    let person = json!([
        {"time": "2026-12-08T00:00:01.000Z", "event": "typed", "text": "Typed\nexactly."},
        {"time": "2026-12-08T00:00:03.000Z", "event": "queued", "text": "Sent meanwhile."}
    ]);
    for (sender, deliveries, expected) in [
        ("unknown", "/absent", &delivery),
        ("sent-by-ac", directory.path().to_str().unwrap(), &delivery),
        ("unknown", directory.path().to_str().unwrap(), &json!([])),
        ("person", "/absent", &person),
    ] {
        let options = ["--json", "--deliveries", deliveries, "--sender", sender];
        let named = if sender == "person" { 3 } else { 5 };
        let found = ac(&[&["statements", "statement-session"], &options[..named]].concat());
        assert!(found.status.success());
        let found: Value = serde_json::from_slice(&found.stdout).unwrap();
        assert_eq!(&found, expected, "{sender}");
    }
    for bad in [
        &["statements", "statement-session", "--sender", "nobody"][..],
        &["statements", "statement-session", "--deliveries"],
        &["statements", "absent-session"],
    ] {
        assert_eq!(ac(bad).status.code(), Some(2));
    }
    let mut help = Command::new(env!("CARGO_BIN_EXE_ac"));
    let help = help
        .args(["conversations", "statements", "--help"])
        .output();
    assert!(
        String::from_utf8_lossy(&help.unwrap().stdout)
            .contains("--sender person|sent-by-ac|automated|unknown")
    );
}

#[path = "command_test/fresh.rs"]
mod fresh;
#[path = "command_test/launcher.rs"]
mod launcher;
#[path = "command_test/recent.rs"]
mod recent;
#[path = "command_test/sources.rs"]
mod sources;
