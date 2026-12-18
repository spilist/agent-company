//! Bind a quota observation to the same CLI configuration used by `enter`.
//!
//! These identities follow overlord's quota adapters. The raw account identifier stays in the
//! CLI's configuration; only the same short digest that overlord exposes is recorded.
use super::{Result, worker::worker};
use rusqlite::{Connection, OpenFlags};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    path::{Path, PathBuf},
    process::Command,
};

#[path = "../../../vendor/overlord/src/quota_collect/go_store.rs"]
mod go_store;
pub use go_store::GO_METERS;

#[derive(Deserialize, Serialize)]
pub struct Binding {
    agent: String,
    account: String,
    home: PathBuf,
    config: Option<PathBuf>,
    #[serde(default)]
    executable: Option<PathBuf>,
    #[serde(default)]
    path: Option<String>,
    #[serde(default)]
    opencode_db: bool,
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

#[derive(Debug)]
pub struct GoLogin;

impl std::fmt::Display for GoLogin {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("This OpenCode Go login type does not support usage checks.")
    }
}

impl std::error::Error for GoLogin {}

fn read_identity(agent: &str, home: &Path, config: Option<&Path>) -> Result<(String, bool)> {
    let spec = worker(agent).ok_or("Unknown worker CLI")?;
    if agent == "opencode" {
        match go_store::profile(home) {
            go_store::Profile::Legacy => {}
            go_store::Profile::Key(key) => {
                return Ok((
                    identity(spec.provider, &Sha256::digest(key.as_bytes()))?,
                    true,
                ));
            }
            go_store::Profile::Unsupported => return Err(GoLogin.into()),
            go_store::Profile::Unverified => {
                return Err("Cannot verify one active OpenCode Go key".into());
            }
        }
    }
    let path = match config {
        Some(dir) => dir.join(
            Path::new(spec.profile)
                .file_name()
                .ok_or("Missing profile name")?,
        ),
        None => home.join(spec.profile),
    };
    let metadata =
        std::fs::metadata(&path).map_err(|_| "Cannot read the CLI account configuration")?;
    if !metadata.is_file() {
        return Err("CLI account configuration must be a file".into());
    }
    if metadata.len() > 1024 * 1024 {
        return Err("CLI account configuration exceeds 1 MiB".into());
    }
    let bytes = std::fs::read(&path).map_err(|_| "Cannot read the CLI account configuration")?;
    let value: Value =
        serde_json::from_slice(&bytes).map_err(|_| "Cannot parse the CLI account configuration")?;
    let digest = if spec.identity.is_empty() {
        if !value.is_object() {
            return Err("CLI profile must be a JSON object".into());
        }
        // Muse usage has no account id. Bind the local profile across probe and launch.
        Sha256::digest(&bytes)
    } else {
        let native = value
            .pointer(spec.identity)
            .and_then(Value::as_str)
            .or_else(|| {
                (agent == "codex")
                    .then(|| value["account_id"].as_str())
                    .flatten()
            })
            .filter(|s| !s.trim().is_empty())
            .ok_or("CLI account has no verifiable native identifier")?;
        Sha256::digest(native.as_bytes())
    };
    Ok((identity(spec.provider, &digest)?, false))
}

fn identity(provider: &str, digest: &[u8]) -> Result<String> {
    let mut identity = format!("{provider}:");
    for byte in &digest[..10] {
        use std::fmt::Write;
        write!(identity, "{byte:02x}")?;
    }
    Ok(identity)
}

fn profile_paths(agent: &str) -> Result<(PathBuf, Option<PathBuf>)> {
    let home = nonempty_absolute(std::env::var_os("HOME"), "HOME")?
        .ok_or("HOME is required for automatic worker selection")?;
    let config = match agent {
        "codex" => nonempty_absolute(std::env::var_os("CODEX_HOME"), "CODEX_HOME")?,
        "claude" => nonempty_absolute(std::env::var_os("CLAUDE_CONFIG_DIR"), "CLAUDE_CONFIG_DIR")?,
        _ => None,
    };
    Ok((home, config))
}

/// A survey can identify the daemon's account even if the starter cannot launch it.
pub fn profile_account(agent: &str) -> Result<String> {
    let (home, config) = profile_paths(agent)?;
    Ok(read_identity(agent, &home, config.as_deref())?.0)
}

impl Binding {
    /// Capture the environment of the starter, not the potentially different tmux server.
    pub fn discover(agent: &str) -> Result<Self> {
        use std::os::unix::fs::PermissionsExt;
        let (home, config) = profile_paths(agent)?;
        let path = std::env::var("PATH").map_err(|_| "Missing or non-UTF8 worker PATH")?;
        let executable = std::env::split_paths(&path)
            .filter(|dir| dir.is_absolute())
            .map(|dir| dir.join(agent))
            .find(|p| {
                p.metadata()
                    .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
            })
            .ok_or("Worker CLI is not installed")?;
        let (account, opencode_db) = read_identity(agent, &home, config.as_deref())?;
        Ok(Self {
            account,
            opencode_db,
            agent: agent.into(),
            home,
            config,
            executable: Some(executable),
            path: Some(path),
        })
    }

    pub fn account(&self) -> &str {
        &self.account
    }

    /// Whether the OpenCode login lives in its v2 database, whose commands run `--standalone`.
    pub fn opencode_db(&self) -> bool {
        self.opencode_db
    }

    pub fn command(&self, agent: &str) -> Result<Command> {
        if self.agent != agent {
            return Err("Worker CLI changed after selection".into());
        }
        let mut cmd = Command::new(self.executable.as_deref().unwrap_or(Path::new(agent)));
        cmd.env_clear().current_dir(&self.home);
        self.apply(&mut cmd);
        Ok(cmd)
    }

    /// Re-read immediately before spawning: a login may have changed since selection.
    pub fn verify(&self) -> Result<()> {
        let (account, opencode_db) =
            read_identity(&self.agent, &self.home, self.config.as_deref())?;
        if account != self.account || opencode_db != self.opencode_db {
            return Err(format!(
                "The {} login does not match its configured quota account",
                self.agent
            )
            .into());
        }
        Ok(())
    }

    /// Whether this OpenCode login's shared local database records a typed free-limit 429
    /// on the current UTC day. Unknown or unreadable evidence stays false.
    pub fn free_exhausted_today(&self, now_ms: u64) -> bool {
        if self.agent != "opencode" {
            return false;
        }
        let path = self.home.join(".local/share/opencode/opencode.db");
        let Ok(db) = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY) else {
            return false;
        };
        let _ = db.busy_timeout(std::time::Duration::ZERO);
        if !db.table_exists(None, "session_message").unwrap_or(false) {
            return false;
        }
        let (Ok(day_start), Ok(now)) = (
            i64::try_from(now_ms.saturating_sub(now_ms % 86_400_000)),
            i64::try_from(now_ms),
        ) else {
            return false;
        };
        db.query_row(
            "SELECT EXISTS(SELECT 1 FROM session_message
             WHERE type='idle'
               AND CASE WHEN time_created >= 100000000000000
                        THEN time_created / 1000 ELSE time_created END BETWEEN ?1 AND ?2
               AND json_valid(data)
               AND json_extract(data,'$.outcome')='failed'
               AND json_extract(data,'$.error.type')='provider.free-limit'
               AND json_extract(data,'$.error.status')=429)",
            [day_start, now],
            |row| row.get::<_, i64>(0),
        )
        .is_ok_and(|found| found != 0)
    }

    /// Override the pane's HOME and provider directory after the usual environment allowlist.
    pub fn apply(&self, command: &mut Command) {
        command.env("HOME", &self.home);
        if let Some(path) = &self.path {
            command.env("PATH", path);
        }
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
        let id = read_identity("codex", dir.path(), None).unwrap().0;
        let binding = Binding {
            agent: "codex".into(),
            account: id.clone(),
            home: dir.path().into(),
            config: None,
            executable: None,
            path: None,
            opencode_db: false,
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
            read_identity("claude", dir.path(), None).unwrap().0,
            "claude:1b746b8b0a0c647f3686"
        );
        assert!(read_identity("muse", dir.path(), None).is_err());
        std::fs::create_dir_all(dir.path().join(".config/muse")).unwrap();
        std::fs::write(dir.path().join(".config/muse/auth.json"), "null").unwrap();
        assert!(read_identity("muse", dir.path(), None).is_err());
    }

    #[test]
    fn free_exhaustion_today_requires_typed_429_in_the_current_utc_day() {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path().join(".local/share/opencode");
        std::fs::create_dir_all(&data).unwrap();
        let db = Connection::open(data.join("opencode.db")).unwrap();
        db.execute_batch(
            "CREATE TABLE credential(integration_id TEXT, active INTEGER, value TEXT);
             CREATE TABLE session_message(id TEXT, session_id TEXT, type TEXT, seq INTEGER,
               time_created INTEGER, time_updated INTEGER, data TEXT);",
        )
        .unwrap();
        let binding = Binding {
            agent: "opencode".into(),
            account: "go:test".into(),
            home: dir.path().into(),
            config: None,
            executable: None,
            path: None,
            opencode_db: true,
        };
        let day = 86_400_000u64;
        let now = day * 20_000 + 1_000;
        let add = |at: u64, data: Value| {
            db.execute(
                "INSERT INTO session_message VALUES('m','s','idle',1,?1,?1,?2)",
                rusqlite::params![at as i64, data.to_string()],
            )
            .unwrap();
        };
        assert!(!binding.free_exhausted_today(now));
        add(
            now - day,
            json!({"outcome":"failed","error":{"type":"provider.free-limit","status":429}}),
        );
        assert!(!binding.free_exhausted_today(now), "yesterday is not today");
        add(
            now,
            json!({"outcome":"failed","error":{"type":"provider.rate-limit","status":429}}),
        );
        assert!(!binding.free_exhausted_today(now));
        add(
            now * 1000,
            json!({"outcome":"failed","error":{"type":"provider.free-limit","status":429}}),
        );
        assert!(
            binding.free_exhausted_today(now),
            "microsecond timestamps count"
        );
        db.execute("DELETE FROM session_message", []).unwrap();
        add(
            (now - day) * 1000,
            json!({"outcome":"failed","error":{"type":"provider.free-limit","status":429}}),
        );
        assert!(
            !binding.free_exhausted_today(now),
            "yesterday in microseconds is not today"
        );
        add(
            now,
            json!({"outcome":"failed","error":{"type":"provider.free-limit","status":429}}),
        );
        assert!(binding.free_exhausted_today(now));
        db.execute(
            "INSERT INTO session_message VALUES('bad','s','idle',2,?1,?1,'not json')",
            [now as i64],
        )
        .unwrap();
        assert!(binding.free_exhausted_today(now));
        db.execute("DELETE FROM session_message WHERE id != 'bad'", [])
            .unwrap();
        assert!(
            !binding.free_exhausted_today(now),
            "malformed JSON is not evidence"
        );
        add(
            now,
            json!({"outcome":"failed","error":{"type":"provider.free-limit","status":429}}),
        );
        let legacy = Binding {
            opencode_db: false,
            ..serde_json::from_value(json!({
                "agent":"opencode","account":"go:test","home":dir.path()
            }))
            .unwrap()
        };
        assert!(
            legacy.free_exhausted_today(now),
            "legacy auth.json logins share the same evidence"
        );
        assert!(!binding.free_exhausted_today(now + day));
        db.execute("DROP TABLE session_message", []).unwrap();
        assert!(
            !binding.free_exhausted_today(now),
            "missing schema is not evidence"
        );
        drop(db);
        std::fs::remove_file(data.join("opencode.db")).unwrap();
        assert!(
            !binding.free_exhausted_today(now),
            "missing database is not evidence"
        );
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
        let account = read_identity("claude", dir.path(), Some(&custom))
            .unwrap()
            .0;
        let binding = Binding {
            agent: "claude".into(),
            account,
            home: dir.path().into(),
            config: Some(custom.clone()),
            executable: None,
            path: None,
            opencode_db: false,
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
