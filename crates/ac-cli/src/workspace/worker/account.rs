//! Bind a quota observation to the same CLI configuration used by `enter`.
//!
//! These identities follow overlord's quota adapters. The raw account identifier stays in the
//! CLI's configuration; only the same short digest that overlord exposes is recorded.
use super::Result;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    path::{Path, PathBuf},
    process::Command,
};

#[derive(Deserialize, Serialize)]
pub(super) struct Binding {
    agent: String,
    account: String,
    home: PathBuf,
    config: Option<PathBuf>,
}

fn nonempty_absolute(value: Option<std::ffi::OsString>, name: &str) -> Result<Option<PathBuf>> {
    let Some(value) = value.filter(|v| !v.is_empty()) else {
        return Ok(None);
    };
    let path = PathBuf::from(value);
    if !path.is_absolute() {
        return Err(
            format!("{name} must be an absolute path for automatic worker selection").into(),
        );
    }
    Ok(Some(path))
}

fn read_identity(agent: &str, home: &Path, config: Option<&Path>) -> Result<String> {
    let path = match agent {
        "codex" => config.unwrap_or(&home.join(".codex")).join("auth.json"),
        "claude" => match config {
            Some(dir) => dir.join(".claude.json"),
            None => home.join(".claude.json"),
        },
        _ => return Err(format!("Cannot verify the logged-in account for {agent}").into()),
    };
    let metadata =
        std::fs::metadata(&path).map_err(|_| "Cannot read the CLI account configuration")?;
    if metadata.len() > 1024 * 1024 {
        return Err("CLI account configuration exceeds 1 MiB".into());
    }
    let value: Value = serde_json::from_slice(
        &std::fs::read(&path).map_err(|_| "Cannot read the CLI account configuration")?,
    )
    .map_err(|_| "Cannot parse the CLI account configuration")?;
    let native = match agent {
        "codex" => value["tokens"]["account_id"]
            .as_str()
            .or_else(|| value["account_id"].as_str()),
        "claude" => value["oauthAccount"]["accountUuid"].as_str(),
        _ => None,
    }
    .filter(|s| !s.is_empty())
    .ok_or("CLI account has no verifiable native identifier")?;
    let digest = Sha256::digest(native.as_bytes());
    let mut identity = format!("{agent}:");
    for byte in &digest[..10] {
        use std::fmt::Write;
        write!(identity, "{byte:02x}")?;
    }
    Ok(identity)
}

impl Binding {
    /// Capture the environment of the starter, not the potentially different tmux server.
    pub(super) fn capture(agent: &str, account: &str) -> Result<Self> {
        let home = nonempty_absolute(std::env::var_os("HOME"), "HOME")?
            .ok_or("HOME is required for automatic worker selection")?;
        let variable = match agent {
            "codex" => "CODEX_HOME",
            "claude" => "CLAUDE_CONFIG_DIR",
            _ => return Err(format!("Cannot verify the logged-in account for {agent}").into()),
        };
        let config = nonempty_absolute(std::env::var_os(variable), variable)?;
        let binding = Self {
            agent: agent.into(),
            account: account.into(),
            home,
            config,
        };
        binding.verify()?;
        Ok(binding)
    }

    /// Re-read immediately before spawning: a login may have changed since selection.
    pub(super) fn verify(&self) -> Result<()> {
        if read_identity(&self.agent, &self.home, self.config.as_deref())? != self.account {
            return Err(format!(
                "The {} login does not match its configured quota account",
                self.agent
            )
            .into());
        }
        Ok(())
    }

    /// Override the pane's HOME and provider directory after the usual environment allowlist.
    pub(super) fn apply(&self, command: &mut Command) {
        command.env("HOME", &self.home);
        let variable = match self.agent.as_str() {
            "codex" => "CODEX_HOME",
            "claude" => "CLAUDE_CONFIG_DIR",
            _ => return,
        };
        match &self.config {
            Some(dir) => {
                command.env(variable, dir);
            }
            None => {
                command.env_remove(variable);
            }
        }
    }
}

#[cfg(test)]
mod tests {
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
        let id = read_identity("codex", dir.path(), None).unwrap();
        let binding = Binding {
            agent: "codex".into(),
            account: id.clone(),
            home: dir.path().into(),
            config: None,
        };
        assert_eq!(id, "codex:1a40d318853e04e906f7");
        binding.verify().unwrap();
        std::fs::write(auth, json!({"tokens":{"account_id":"another"}}).to_string()).unwrap();
        assert!(binding.verify().is_err());
        std::fs::write(
            dir.path().join(".claude.json"),
            json!({"oauthAccount":{"accountUuid":"claude-user"}}).to_string(),
        )
        .unwrap();
        assert_eq!(
            read_identity("claude", dir.path(), None).unwrap(),
            "claude:1b746b8b0a0c647f3686"
        );
        assert!(read_identity("muse", dir.path(), None).is_err());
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
        let account = read_identity("claude", dir.path(), Some(&custom)).unwrap();
        let binding = Binding {
            agent: "claude".into(),
            account,
            home: dir.path().into(),
            config: Some(custom.clone()),
        };
        let serialized = serde_json::to_vec(&binding).unwrap();
        assert!(
            !String::from_utf8(serialized.clone())
                .unwrap()
                .contains("private")
        );
        let loaded: Binding = serde_json::from_slice(&serialized).unwrap();
        loaded.verify().unwrap();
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
        assert!(loaded.verify().is_err());
    }
}
