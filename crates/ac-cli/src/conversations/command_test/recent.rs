use super::*;
use std::{io::Write, path::Path, process::Stdio};

fn command(root: &Path) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_ac"));
    cmd.arg("conversations")
        .current_dir(root)
        .env("XDG_STATE_HOME", root)
        .env("HOME", root);
    cmd
}

pub(super) fn read(root: &Path, args: &[&str]) -> Value {
    read_in(root, root, args)
}

pub(super) fn read_in(root: &Path, cwd: &Path, args: &[&str]) -> Value {
    let output = command(root).current_dir(cwd).args(args).output().unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).unwrap()
}

#[test]
fn successor_discovers_corrections_without_a_forward_and_a_late_repeat_cannot_displace_them() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let other = worktree(root);
    let nested = other.join("nested");
    fs::create_dir(&nested).unwrap();
    let submit = |cwd: &Path, session: &str, turn: &str, text: &str| {
        let mut cmd = command(root);
        let mut child = cmd
            .current_dir(cwd)
            .args(["context-hook", "codex"])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let event = json!({"hook_event_name":"UserPromptSubmit","session_id":session,"turn_id":turn,"prompt":text});
        write!(child.stdin.take().unwrap(), "{event}").unwrap();
        assert_eq!(child.wait().unwrap().success(), !text.is_empty());
    };
    submit(root, "main", "1", "Check progress");
    submit(root, "side", "2", "Retire a role?");
    submit(&nested, "other", "3", "Propose changes only");
    let linked = read_in(root, &other, &["recent"]);
    assert_eq!(linked["entries"][0]["excerpt"], "Propose changes only");
    assert_eq!(linked["entries"].as_array().unwrap().len(), 1);
    assert_eq!(read_in(root, &nested, &["recent"]), linked);
    let correction = format!("Keep it. {}", "é".repeat(300));
    submit(root, "side", "2", &correction);
    submit(root, "side", "2", "Retire a role?");
    submit(root, "side", "3", "");
    let recent = read(root, &["recent"]);
    assert_eq!(recent["entries"].as_array().unwrap().len(), 3);
    assert_eq!(recent["entries"][0]["session"], "side");
    assert_eq!(recent["entries"][0]["truncated"], true);
    let id = recent["entries"][0]["id"].to_string();
    assert_eq!(read(root, &["input", "side", &id])["text"], correction);
    assert_eq!(recent["entries"][1]["repeats"], 1);
    assert_eq!(
        read(root, &["inputs", "side"])["entries"]
            .as_array()
            .unwrap()
            .len(),
        3
    );
    assert_eq!(recent["recent_gaps"][0]["session"], "side");
    assert_eq!(read_in(root, &other, &["recent"])["recent_gaps"], json!([]));
    assert_eq!(recent["authority"], "none");
    assert_eq!(recent["action"], "unknown");
    for _ in 0..10 {
        submit(root, "side", "", "Same words, unknown turn");
    }
    let page = read(root, &["recent"]);
    let cursor = page["next_before"].to_string();
    submit(root, "side", "5", "A later correction");
    let older = read(root, &["recent", &cursor]);
    assert_eq!(older["entries"], recent["entries"]);
    assert!(older["next_before"].is_null());
    assert_eq!(
        read(root, &["recent"])["entries"][0]["excerpt"],
        "A later correction"
    );
}

pub(super) fn worktree(root: &Path) -> std::path::PathBuf {
    for args in [
        &["init", "--quiet"][..],
        &[
            "-c",
            "user.name=test",
            "-c",
            "user.email=fixture",
            "commit",
            "--allow-empty",
            "-qm",
            "test",
        ],
        &["worktree", "add", "--quiet", "--detach", "tree"],
    ] {
        assert!(
            Command::new("git")
                .current_dir(root)
                .args(args)
                .status()
                .unwrap()
                .success()
        );
    }
    let tree = root.join("tree");
    assert!(tree.join(".git").is_file());
    tree
}

#[test]
fn recent_reads_earlier_history_without_upgrading_or_claiming_gap_coverage() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let init = Command::new("git")
        .current_dir(root)
        .args(["init", "--quiet"])
        .status();
    assert!(init.unwrap().success());
    fs::create_dir(root.join("agent-company")).unwrap();
    let db = rusqlite::Connection::open(root.join("agent-company/codex-inputs.sqlite3")).unwrap();
    db.execute_batch("CREATE TABLE input_event(id INTEGER PRIMARY KEY,session TEXT,turn TEXT,text TEXT,provider TEXT,checkout TEXT,source TEXT,at INTEGER);").unwrap();
    db.execute(
        "INSERT INTO input_event VALUES(1,'side','t','correction','codex',?1,NULL,42)",
        [root.canonicalize().unwrap().to_str().unwrap()],
    )
    .unwrap();
    let result = read(root, &["recent"]);
    assert_eq!(result["entries"][0]["excerpt"], "correction");
    assert!(result["entries"][0]["repeats"].is_null());
    assert!(result["recent_gaps"].is_null());
    assert!(!db.column_exists(None, "input_event", "goal").unwrap());
}
