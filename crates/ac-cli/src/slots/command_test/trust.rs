use super::Fixture;
use serde_json::Value;
use std::{fs, process::Command};

#[test]
fn trust_setup_records_decisions_and_revocation_preserves_other_entries() {
    use std::io::Write;
    use std::process::Stdio;
    let fixture = Fixture::new();
    let home = fixture.root.path().join("home");
    fs::create_dir(&home).unwrap();
    fs::create_dir(home.join(".codex")).unwrap();
    // Trust records use the canonical slot root, including macOS's /private/var.
    let slots = fs::canonicalize(fixture.slots()).unwrap();
    let preexisting = slots.join("1");
    fs::write(
        home.join(".codex/config.toml"),
        format!(
            "[projects.\"{}\"]\ntrust_level = \"trusted\"\n",
            preexisting.display()
        ),
    )
    .unwrap();
    let invoke = |args: &[&str], input: &str| {
        let mut process = Command::new(env!("CARGO_BIN_EXE_ac"))
            .args(["slot", "trust"])
            .args(args)
            .env("HOME", &home)
            .env_remove("CODEX_HOME")
            .env_remove("CLAUDE_CONFIG_DIR")
            .env("AC_SLOTS", fixture.slots())
            .env("AC_SLOT_COUNT", "2")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        process
            .stdin
            .take()
            .unwrap()
            .write_all(input.as_bytes())
            .unwrap();
        let output = process.wait_with_output().unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        output
    };
    invoke(&["setup"], "no\nCommander\nyes\nCommander\n");
    let state: Value = serde_json::from_slice(&invoke(&["status"], "").stdout).unwrap();
    assert_eq!(state["decisions"]["codex"]["consented"], true);
    assert_eq!(state["decisions"]["claude"]["consented"], false);
    assert_eq!(state["decisions"]["codex"]["actor"], "Commander");
    assert!(
        state["decisions"]["codex"]["at_unix_seconds"]
            .as_u64()
            .unwrap()
            > 0
    );
    assert!(!state["machine"].as_str().unwrap().is_empty());
    let owned = state["decisions"]["codex"]["owned"].as_array().unwrap();
    assert!(!owned.iter().any(|p| p.as_str() == preexisting.to_str()));
    let actual_cwd = slots.join("2");
    assert!(owned.iter().any(|p| p.as_str() == actual_cwd.to_str()));
    assert!(!home.join(".claude.json").exists());
    assert!(
        fs::read_to_string(home.join(".codex/config.toml"))
            .unwrap()
            .contains("trust_level")
    );
    // Re-running setup requires no answer; it does not invent consent for Claude.
    invoke(&["setup"], "");
    invoke(&["revoke", "codex"], "Commander\n");
    let state: Value = serde_json::from_slice(&invoke(&["status"], "").stdout).unwrap();
    assert_eq!(state["decisions"]["codex"]["consented"], false);
    assert_eq!(
        state["decisions"]["codex"]["history"][0]["actor"],
        "Commander"
    );
    assert_eq!(state["decisions"]["codex"]["history"][0]["consented"], true);
    let config = fs::read_to_string(home.join(".codex/config.toml")).unwrap();
    assert_eq!(config.matches("trust_level").count(), 1);
    assert!(config.contains(preexisting.to_str().unwrap()));
    assert_eq!(
        state["decisions"]["codex"]["owned"]
            .as_array()
            .unwrap()
            .len(),
        0
    );
}
