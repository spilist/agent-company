use serde_json::{Value, json};
use std::{fs, process::Command};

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
    for operation in ["import-codex", "select-codex"] {
        let command = || {
            let mut command = Command::new(env!("CARGO_BIN_EXE_ac"));
            command.args(["conversations", operation]).arg(&store);
            if operation == "select-codex" {
                command.arg("none");
            }
            command.arg(&log);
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

#[test]
fn imported_conversation_is_available_through_cli_context_and_markdown_views() {
    let directory = tempfile::tempdir().unwrap();
    let store = directory.path().join("store");
    let log = directory.path().join("source.jsonl");
    let records = [
        json!({"type": "session_meta", "payload": {"id": "cli-session"}}),
        json!({"type": "response_item", "timestamp": "2026-12-05T00:00:00.000Z", "payload": {
            "type": "message", "role": "user", "id": "original-request", "content": [{"type": "input_text", "text": "Keep this exact request."}]
        }}),
    ];
    fs::write(
        &log,
        records
            .iter()
            .map(|record| format!("{record}\n"))
            .collect::<String>(),
    )
    .unwrap();
    let imported = Command::new(env!("CARGO_BIN_EXE_ac"))
        .args(["conversations", "import-codex"])
        .arg(&store)
        .arg(&log)
        .output()
        .unwrap();
    assert!(
        imported.status.success(),
        "{}",
        String::from_utf8_lossy(&imported.stderr)
    );
    let receipts: Value = serde_json::from_slice(&imported.stdout).unwrap();
    assert_eq!(receipts[0]["inserted"], 1);
    let viewed = Command::new(env!("CARGO_BIN_EXE_ac"))
        .args(["conversations", "show"])
        .arg(&store)
        .args(["cli-session", "original-request"])
        .output()
        .unwrap();
    assert!(viewed.status.success());
    let conversation: Value = serde_json::from_slice(&viewed.stdout).unwrap();
    assert_eq!(
        conversation["entries"][0]["event"]["content"][0]["text"],
        "Keep this exact request."
    );
    assert_eq!(conversation["entries"][0]["event"]["origin"], "unknown");
    let rendered = Command::new(env!("CARGO_BIN_EXE_ac"))
        .args(["conversations", "export"])
        .arg(&store)
        .arg("cli-session")
        .output()
        .unwrap();
    assert!(rendered.status.success());
    assert!(
        String::from_utf8(rendered.stdout)
            .unwrap()
            .contains("Keep this exact request.")
    );
    let absent = Command::new(env!("CARGO_BIN_EXE_ac"))
        .args(["conversations", "show"])
        .arg(&store)
        .arg("absent-session")
        .output()
        .unwrap();
    assert_eq!(absent.status.code(), Some(2));
}
