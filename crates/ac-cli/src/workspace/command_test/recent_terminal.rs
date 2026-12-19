//! What the commander said to main in a terminal reaches only the commander's own view.
use super::{Workspace, conversation::start};
use serde_json::{Value, json};

fn row(uuid: &str, second: u8, text: &str, automated: bool) -> Value {
    let origin = if automated {
        json!({"kind": "task-notification", "producer": "session-task", "runId": "0aaaaaaaa-00000000"})
    } else {
        json!({"kind": "human"})
    };
    json!({
        "parentUuid": "00000000-0000-4000-8000-0000000000aa", "isSidechain": false,
        "promptId": "00000000-0000-4000-8000-0000000000bb", "type": "user",
        "message": {"role": "user", "content": text}, "origin": origin,
        "turnOrigin": if automated { "task-notification" } else { "human" },
        "uuid": uuid, "timestamp": format!("2026-12-08T00:00:{second:02}.000Z"),
        "userType": "external", "entrypoint": "cli", "cwd": "/work/project",
        "sessionId": "fixture-worker-a", "version": "2.1.337", "gitBranch": "main"
    })
}

#[test]
fn only_the_commander_sees_the_persons_terminal_words_to_every_main_that_held() {
    let w = Workspace::new();
    start(&w);
    let log = w.directory.path().join("main.jsonl");
    let rows = [
        row("typed-1", 1, "Open the recent work.", false),
        row("notice", 2, "A task finished.", true),
        row("typed-2", 3, "And the second thing.", false),
    ];
    std::fs::write(
        &log,
        rows.iter().map(|r| format!("{r}\n")).collect::<String>(),
    )
    .unwrap();
    let imported = std::process::Command::new(env!("CARGO_BIN_EXE_ac"))
        .args(["conversations", "import", "claude"])
        .arg(&w.store)
        .arg(&log)
        .output()
        .unwrap();
    assert!(
        imported.status.success(),
        "{}",
        String::from_utf8_lossy(&imported.stderr)
    );

    let shown = w.show()["terminal"].clone();
    let texts: Vec<_> = shown["statements"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["text"].as_str().unwrap())
        .collect();
    assert_eq!(texts, ["Open the recent work.", "And the second thing."]);
    assert_eq!(shown["statements"][0]["session"], "worker-a");
    assert_eq!(shown["statements"][0]["event"], "typed-1");
    assert_eq!(shown["read_through"], "2026-12-08T00:00:03.000Z");
    assert_eq!(shown["unread"], json!([]));
    assert!(shown["statements"][0]["treatment"].is_null());
    // A worker's whole view and the commander's task view never hold them.
    assert!(w.show_as("worker-a").get("terminal").is_none());
    assert!(w.show_as("worker-b").get("terminal").is_none());
}
