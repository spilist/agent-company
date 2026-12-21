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
    for operation in ["import", "select"] {
        let command = || {
            let mut command = Command::new(env!("CARGO_BIN_EXE_ac"));
            command
                .args(["conversations", operation, "codex"])
                .arg(&store);
            if operation == "select" {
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

fn rows_digest(store: &std::path::Path) -> String {
    use sha2::{Digest, Sha256};
    let db = rusqlite::Connection::open(store.join("conversations.sqlite3")).unwrap();
    let query = "SELECT group_concat(event_json, char(10) ORDER BY sequence) FROM events";
    let rows: String = db.query_row(query, [], |row| row.get(0)).unwrap();
    let digest = Sha256::digest(rows);
    digest.iter().map(|byte| format!("{byte:02x}")).collect()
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
        .args(["conversations", "import", "codex"])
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
    assert_eq!(
        rows_digest(&store),
        "fb9165b621be073aec1df1d1487d7c2c8a88c4c180e4a8b8703fea1c1db720bd"
    );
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

#[test]
fn statements_prints_only_the_persons_messages_from_the_archive() {
    let directory = tempfile::tempdir().unwrap();
    let store = directory.path().join("store");
    let log = directory.path().join("transcript.jsonl");
    let row = |kind: &str, id: &str, second: u8, extra: Value| {
        let mut row = json!({"type": kind, "uuid": id, "sessionId": "statement-session", "timestamp": format!("2026-12-08T00:00:0{second}.000Z"), "isSidechain": false});
        for (key, value) in extra.as_object().unwrap() {
            row[key] = value.clone();
        }
        format!("{row}\n")
    };
    let human = json!({"kind": "human"});
    let lines = [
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
            json!({"message": {"content": "Agent Company delivery delivery-1. Read it."}, "origin": human, "promptSource": "typed"}),
        ),
    ];
    fs::write(&log, lines.concat()).unwrap();
    let ac = |args: &[&str]| {
        let mut command = Command::new(env!("CARGO_BIN_EXE_ac"));
        let agent = (args[0] == "import").then_some("claude");
        command.arg("conversations").arg(args[0]).args(agent);
        command.arg(&store).args(&args[1..]).output().unwrap()
    };
    assert!(ac(&["import", log.to_str().unwrap()]).status.success());
    assert_eq!(
        rows_digest(&store),
        "f29712f460017b05090ab77d4f34524a0236cd3800f0c2f154eef3554f63129b"
    );
    let unverified = ac(&["statements", "statement-session"]);
    assert!(unverified.status.success());
    assert!(String::from_utf8_lossy(&unverified.stderr).contains("No delivery table was read"));
    assert_eq!(
        String::from_utf8(unverified.stdout).unwrap(),
        "## 2026-12-08T00:00:01.000Z typed\n\n```text\nTyped\nexactly.\n```\n\n## 2026-12-08T00:00:03.000Z queued\n\n```text\nSent meanwhile.\n```\n\n"
    );
    let unknown = ac(&[
        "statements",
        "statement-session",
        "--json",
        "--sender",
        "unknown",
    ]);
    let unknown: Value = serde_json::from_slice(&unknown.stdout).unwrap();
    assert_eq!(unknown[0]["event"], "delivery");
    assert_eq!(unknown.as_array().unwrap().len(), 1);

    let workspace = directory.path().join("workspace");
    fs::create_dir(&workspace).unwrap();
    let db = rusqlite::Connection::open(workspace.join("journal.sqlite3")).unwrap();
    db.execute_batch("CREATE TABLE workspace_deliveries (id TEXT PRIMARY KEY, document TEXT NOT NULL); INSERT INTO workspace_deliveries VALUES ('delivery-1', '{\"provider_session\":\"statement-session\"}');").unwrap();
    drop(db);
    let deliveries = ["--deliveries", workspace.to_str().unwrap()];
    let sent = ac(&[
        &[
            "statements",
            "statement-session",
            "--sender",
            "sent-by-ac",
            "--json",
        ],
        &deliveries[..],
    ]
    .concat());
    let sent: Value = serde_json::from_slice(&sent.stdout).unwrap();
    assert_eq!(
        sent,
        json!([{"time": "2026-12-08T00:00:05.000Z", "event": "delivery", "text": "Agent Company delivery delivery-1. Read it."}])
    );
    let person = ac(&[
        &["statements", "statement-session", "--json"],
        &deliveries[..],
    ]
    .concat());
    let person: Value = serde_json::from_slice(&person.stdout).unwrap();
    assert_eq!(person.as_array().unwrap().len(), 2);

    for bad in [
        &["statements", "statement-session", "--sender", "nobody"][..],
        &["statements", "statement-session", "--deliveries"],
        &["statements", "absent-session"],
    ] {
        assert_eq!(ac(bad).status.code(), Some(2));
    }
    let help = Command::new(env!("CARGO_BIN_EXE_ac"))
        .args(["conversations", "statements", "--help"])
        .output()
        .unwrap();
    assert!(
        String::from_utf8(help.stdout)
            .unwrap()
            .contains("--sender person|sent-by-ac|automated|unknown")
    );
}

#[path = "command_test/fresh.rs"]
mod fresh;
#[path = "command_test/fresh_alignment.rs"]
mod fresh_alignment;
#[path = "command_test/fresh_edges.rs"]
mod fresh_edges;
#[path = "command_test/fresh_evidence.rs"]
mod fresh_evidence;
#[path = "command_test/fresh_gaps.rs"]
mod fresh_gaps;
#[path = "command_test/fresh_helpers.rs"]
mod fresh_helpers;
#[path = "command_test/recent.rs"]
mod recent;
#[path = "command_test/sources.rs"]
mod sources;

#[test]
fn wrapper_survives_missing_target_and_reports_stale_or_missing_binary() {
    use sha2_10::{Digest, Sha256};
    use std::{
        io::Write,
        os::unix::fs::{PermissionsExt, symlink},
        process::Stdio,
    };
    let tmp = tempfile::tempdir().unwrap();
    let tree = recent::worktree(tmp.path());
    let root = tree.as_path();
    let dir = root.join(".tools/context-generations/gen.test");
    fs::create_dir_all(&dir).unwrap();

    fs::create_dir(root.join("nested")).unwrap();
    symlink(
        "context-generations/gen.test",
        root.join(".tools/context-current"),
    )
    .unwrap();
    symlink(env!("CARGO_BIN_EXE_ac"), root.join("ac")).unwrap();
    let binary = dir.join("ac-context");
    let seal = || {
        let hash = Sha256::digest(fs::read(&binary).unwrap());
        fs::write(
            dir.join("binary.manifest"),
            format!("{hash:x}  .tools/context-generations/gen.test/ac-context\n"),
        )
        .unwrap();
    };
    let run = |provider: &str, prompt: &str| {
        let settings = if provider == "codex" {
            include_str!("../../../../.codex/hooks.json")
        } else {
            include_str!("../../../../.claude/settings.json")
        };
        let config: Value = serde_json::from_str(settings).unwrap();
        let args = config["hooks"]["UserPromptSubmit"][0]["hooks"][0]["command"]
            .as_str()
            .unwrap()
            .split_whitespace()
            .collect::<Vec<_>>();
        assert_eq!(args, ["ac", "conversations", "launch", provider]);
        let mut child = Command::new(args[0])
            .env("PATH", root)
            .args(&args[1..])
            .current_dir(root.join("nested"))
            .env("HOME", root)
            .env("XDG_STATE_HOME", root)
            .env("AC_CONTEXT_GOAL", "shared")
            .env("CLAUDE_PROJECT_DIR", root)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let _ = child.stdin.take().unwrap().write_all(prompt.as_bytes());
        let output = child.wait_with_output().unwrap();
        assert!(output.status.success());
        String::from_utf8(output.stdout).unwrap()
    };
    assert!(run("codex", "").contains("unavailable"));
    let success = fs::read("/usr/bin/true").unwrap();
    let mut failure = fs::read("/usr/bin/false").unwrap();
    if failure == success {
        failure.push(b'\n');
    }
    let install = |content: &[u8]| {
        fs::write(&binary, content).unwrap();
        fs::set_permissions(&binary, fs::Permissions::from_mode(0o755)).unwrap();
    };
    install(&success);
    seal();
    install(&failure);
    assert!(run("codex", "").contains("failed verification"));
    assert!(!root.join(".tools/context-verified").exists());
    seal();
    assert!(run("codex", "").contains("cannot report a stale build"));
    assert!(root.join(".tools/context-verified").exists());
    install(&success);
    assert!(run("codex", "").contains("failed verification"));
    fs::copy(env!("CARGO_BIN_EXE_ac"), &binary).unwrap();
    assert!(
        Command::new("strip")
            .arg(&binary)
            .status()
            .unwrap()
            .success()
    );
    seal();
    fs::create_dir(root.join("crates")).unwrap();
    let mut manifest = String::new();
    for file in [
        ".claude/settings.json",
        ".codex/hooks.json",
        "vendor/overlord/src/file_state/input_box/row.rs",
        "tools/xtask/main.rs",
        "Cargo.toml",
        "Cargo.lock",
        "rust-toolchain.toml",
    ] {
        let path = root.join(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, "").unwrap();
        manifest.push_str(&format!("{:x}  {file}\n", Sha256::digest(b"")));
    }
    fs::write(dir.join("source.manifest"), manifest).unwrap();
    for agent in ["codex", "claude"] {
        fs::write(root.join("tools/xtask/main.rs"), "").unwrap();
        assert!(run(agent, "invalid").contains("may not be captured"));
        let event = json!({"hook_event_name":"UserPromptSubmit","session_id":agent,"turn_id":"t","prompt":"captured","transcript_path":root.join("transcript")});
        let result = run(agent, &event.to_string());
        assert!(!result.contains("last verified"), "{agent}: {result}");
        fs::write(root.join("tools/xtask/main.rs"), "changed").unwrap();
        let mut stale = event.clone();
        stale["session_id"] = json!(format!("{agent}-stale"));
        let result = run(agent, &stale.to_string());
        assert!(result.contains("last verified"), "{agent}: {result}");
        assert!(run(agent, "invalid").contains("last verified"));
        let db =
            rusqlite::Connection::open(root.join("agent-company/codex-inputs.sqlite3")).unwrap();
        let text: String = db
            .query_row(
                "SELECT text FROM input_event WHERE session=?1",
                [agent],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(text, "captured");
        let count: i64 = db
            .query_row(
                "SELECT count(*) FROM input_event WHERE session=?1",
                [format!("{agent}-stale")],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(count, 1);
    }
    let feed = recent::read(root, &["goal", "shared"]);
    assert_eq!(feed["entries"].as_array().unwrap().len(), 4);
    assert_eq!(feed["entries"][0]["excerpt"], "captured");
    let local = recent::read(root, &["recent"]);
    assert_eq!(local["entries"], feed["entries"]);
    let nested = recent::read_in(root, &root.join("nested"), &["recent"]);
    assert_eq!(nested["entries"].as_array().unwrap().len(), 4);
    assert_eq!(nested, local);
    assert_eq!(
        recent::read_in(root, tmp.path(), &["recent"])["entries"],
        json!([])
    );
    assert!(!root.join("target").exists());
    let git = std::env::split_paths(&std::env::var_os("PATH").unwrap())
        .map(|dir| dir.join("git"))
        .find(|path| path.is_file())
        .unwrap();
    symlink(git, root.join("git")).unwrap();
    fs::rename(root.join(".tools"), tmp.path().join(".tools")).unwrap();
    fs::write(root.join("tools/xtask/main.rs"), "").unwrap();
    let prompt = json!({"hook_event_name":"UserPromptSubmit","session_id":"linked","turn_id":"t","prompt":"in the slot"}).to_string();
    let output = run("codex", &prompt);
    assert!(!output.contains("systemMessage"), "{output}");
    assert_eq!(
        recent::read(root, &["recent"])["entries"][0]["excerpt"],
        "in the slot"
    );
    fs::write(root.join("tools/xtask/main.rs"), "changed").unwrap();
    assert!(run("claude", &prompt).contains("last verified"));
    fs::create_dir(root.join(".tools")).unwrap();
    symlink(
        "context-generations/gen.broken",
        root.join(".tools/context-current"),
    )
    .unwrap();
    assert!(run("codex", &prompt).contains("unavailable"));
    fs::remove_file(root.join(".tools/context-current")).unwrap();
    fs::write(
        root.join(".git"),
        format!("gitdir: {}\n", tmp.path().join(".git").display()),
    )
    .unwrap();
    assert!(run("codex", &prompt).contains("unavailable"));
}
