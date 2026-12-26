use super::*;
use serde_json::json;

#[test]
fn ids_match_overlord_and_a_login_change_is_detected() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join(".codex")).unwrap();
    let auth = dir.path().join(".codex/auth.json");
    std::fs::write(
        &auth,
        json!({"tokens":{"account_id":"account-private"}}).to_string(),
    )
    .unwrap();
    let id = read_identity("codex", dir.path(), None, None, &no_keys)
        .unwrap()
        .account;
    let binding = Binding {
        agent: "codex".into(),
        account: id.clone(),
        home: dir.path().into(),
        config: None,
        executable: None,
        path: None,
        opencode_db: false,
        route: None,
        own_sign_in_chosen: false,
    };
    assert_eq!(id, "codex:1a40d318853e04e906f7");
    binding.verify(&no_keys).unwrap();
    std::fs::write(auth, json!({"tokens":{"account_id":"another"}}).to_string()).unwrap();
    assert!(binding.verify(&no_keys).is_err());
    std::fs::write(
        dir.path().join(".claude.json"),
        json!({"oauthAccount":{"accountUuid":"claude-user"}}).to_string(),
    )
    .unwrap();
    assert_eq!(
        read_identity("claude", dir.path(), None, None, &no_keys)
            .unwrap()
            .account,
        "claude:1b746b8b0a0c647f3686"
    );
    assert!(read_identity("muse", dir.path(), None, None, &no_keys).is_err());
    std::fs::create_dir_all(dir.path().join(".config/muse")).unwrap();
    std::fs::write(dir.path().join(".config/muse/auth.json"), "null").unwrap();
    assert!(read_identity("muse", dir.path(), None, None, &no_keys).is_err());
}

#[test]
fn custom_config_and_command_environment_are_bound_to_the_selected_login() {
    let dir = tempfile::tempdir().unwrap();
    let custom = dir.path().join("custom");
    std::fs::create_dir(&custom).unwrap();
    std::fs::write(
        custom.join(".claude.json"),
        json!({"oauthAccount":{"accountUuid":"private"}}).to_string(),
    )
    .unwrap();
    let account = read_identity("claude", dir.path(), Some(&custom), None, &no_keys)
        .unwrap()
        .account;
    let binding = Binding {
        agent: "claude".into(),
        account,
        home: dir.path().into(),
        config: Some(custom.clone()),
        executable: None,
        path: None,
        opencode_db: false,
        route: None,
        own_sign_in_chosen: false,
    };
    let serialized = serde_json::to_vec(&binding).unwrap();
    assert!(
        !String::from_utf8(serialized.clone())
            .unwrap()
            .contains("private")
    );
    let loaded: Binding = serde_json::from_slice(&serialized).unwrap();
    loaded.verify(&no_keys).unwrap();
    let mut command = Command::new("claude");
    command
        .env("HOME", "/wrong")
        .env("CLAUDE_CONFIG_DIR", "/wrong");
    loaded.apply(&mut command);
    let env: std::collections::HashMap<_, _> = command.get_envs().collect();
    assert_eq!(
        env[std::ffi::OsStr::new("HOME")],
        Some(dir.path().as_os_str())
    );
    assert_eq!(
        env[std::ffi::OsStr::new("CLAUDE_CONFIG_DIR")],
        Some(custom.as_os_str())
    );
    std::fs::write(custom.join(".claude.json"), "{}").unwrap();
    assert!(loaded.verify(&no_keys).is_err());
}
