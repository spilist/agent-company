use super::*;
use serde_json::json;
use std::path::Path;

const OWN: &str = "codex:1a40d318853e04e906f7";

fn home() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join(".codex")).unwrap();
    std::fs::write(
        dir.path().join(".codex/auth.json"),
        json!({"tokens":{"account_id":"account-private"}}).to_string(),
    )
    .unwrap();
    dir
}

fn write(home: &Path, text: &str) {
    std::fs::write(home.join(".codex/config.toml"), text).unwrap();
}

fn read(home: &Path) -> Result<Identity> {
    read_identity("codex", home, None, None, &no_keys)
}

#[test]
fn a_default_sign_in_must_be_the_cli_own_route() {
    let dir = home();
    let home = dir.path();
    assert_eq!(read(home).unwrap().account, OWN);
    for accepted in [
        "model = \"m\"\n",
        "model_provider = \"openai\"\n",
        "cli_auth_credentials_store = \"file\"\n",
        "model = \"m\"\nmodel_provider = \"openai\"\ncli_auth_credentials_store = \"file\"\n",
        "[model_providers.gate]\nbase_url = \"https://unused.example/v1\"\n",
    ] {
        write(home, accepted);
        assert_eq!(read(home).unwrap().account, OWN, "{accepted}");
    }
    let rejects = [
        "profile = \"og\"\n".to_owned(),
        "model_provider = \"gate\"\n".to_owned(),
        "model_provider = \"\"\n".to_owned(),
        "model_provider = 7\n".to_owned(),
        "model_provider = \"openai\"\n[model_providers.openai]\nbase_url = \"https://secret.example/v1\"\n".to_owned(),
        "openai_base_url = \"https://secret.example/v1\"\n".to_owned(),
        "chatgpt_base_url = \"https://secret.example/backend\"\n".to_owned(),
        "forced_login_method = \"api\"\n".to_owned(),
        "forced_chatgpt_workspace_id = \"workspace-secret\"\n".to_owned(),
        "forced_chatgpt_workspace_id = [\"workspace-secret\"]\n".to_owned(),
        "model_providers = \"secret\"\n".to_owned(),
        "cli_auth_credentials_store = \"keyring\"\n".to_owned(),
        "cli_auth_credentials_store = \"auto\"\n".to_owned(),
        "cli_auth_credentials_store = 7\n".to_owned(),
        "model = [\n".to_owned(),
    ];
    for rejected in rejects {
        write(home, &rejected);
        let error = read(home).err().unwrap();
        assert_eq!(
            error.downcast_ref::<RouteProblem>(),
            Some(&RouteProblem::Own),
            "{rejected}"
        );
        for private in ["secret.example", "workspace-secret", "secret"] {
            assert!(!error.to_string().contains(private), "{rejected}: {error}");
        }
    }
    std::fs::remove_file(home.join(".codex/auth.json")).unwrap();
    write(home, "model_provider = \"gate\"\n");
    assert_eq!(
        read(home).err().unwrap().downcast_ref::<RouteProblem>(),
        Some(&RouteProblem::Own)
    );
    write(home, "model = [\n");
    std::fs::write(
        home.join(".claude.json"),
        json!({"oauthAccount":{"accountUuid":"claude-user"}}).to_string(),
    )
    .unwrap();
    assert!(
        read_identity("claude", home, None, None, &no_keys)
            .unwrap()
            .account
            .starts_with("claude:")
    );
    // A named Claude start needs no login that ac can read.
    assert!(!start_binds_its_login("claude").unwrap());
}

#[test]
fn a_default_binding_rechecks_a_changed_config() {
    let dir = home();
    let home = dir.path();
    let plain = read(home).unwrap();
    let binding = |own: bool| Binding {
        agent: "codex".into(),
        account: plain.account.clone(),
        home: home.into(),
        config: None,
        executable: None,
        path: None,
        opencode_db: false,
        route: None,
        own_sign_in_chosen: own,
    };
    binding(true).verify(&no_keys).unwrap();
    binding(false).verify(&no_keys).unwrap();
    write(home, "model_provider = \"gate\"\n");
    for own in [false, true] {
        assert_eq!(
            binding(own)
                .verify(&no_keys)
                .unwrap_err()
                .downcast_ref::<RouteProblem>(),
            Some(&RouteProblem::Own)
        );
    }
    let custom = tempfile::tempdir().unwrap();
    std::fs::create_dir(custom.path().join("profile")).unwrap();
    std::fs::write(
        custom.path().join("profile/auth.json"),
        json!({"tokens":{"account_id":"custom"}}).to_string(),
    )
    .unwrap();
    std::fs::write(
        custom.path().join("profile/config.toml"),
        "openai_base_url = \"https://secret.example/v1\"\n",
    )
    .unwrap();
    assert_eq!(
        read_identity(
            "codex",
            home,
            Some(&custom.path().join("profile")),
            None,
            &no_keys
        )
        .err()
        .unwrap()
        .downcast_ref::<RouteProblem>(),
        Some(&RouteProblem::Own)
    );
    assert_eq!(plain.account, OWN);
}
