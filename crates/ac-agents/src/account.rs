//! Bind a quota observation to the same CLI configuration used by `enter`.
//!
//! These identities follow overlord's quota adapters. The raw account identifier stays in the
//! CLI's configuration; only the same short digest that overlord exposes is recorded.
use super::{Result, worker::worker};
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
mod route;
mod shell;
pub use route::{Route, RouteProblem, label};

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
    /// The CLI profile this start runs, when the installation names one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    route: Option<Route>,
    /// The installation chose the CLI's own sign-in on a machine that also has profiles.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    own: bool,
    /// The starter's login shell, which the pane asks too so that both read the same key.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    shell: Option<PathBuf>,
}

/// One reading of a CLI's login: its account, and what a configured profile adds.
struct Identity {
    account: String,
    opencode_db: bool,
    route: Option<Route>,
    secret: Option<(String, String)>,
}

impl Identity {
    fn plain(account: String, opencode_db: bool) -> Self {
        Self {
            account,
            opencode_db,
            route: None,
            secret: None,
        }
    }
}

/// The installation's profile for AGENT, `AC_WORKER_PROFILE_AGENT`, as `AC_WORKER_MODEL_AGENT`
/// names its model. Every start of that CLI from this environment runs the profile.
pub fn profile_setting(agent: &str) -> Result<Option<String>> {
    let key = format!("AC_WORKER_PROFILE_{}", agent.to_ascii_uppercase());
    match std::env::var_os(&key).filter(|v| !v.is_empty()) {
        None => Ok(None),
        Some(value) => Ok(Some(
            value
                .into_string()
                .map_err(|_| format!("{key} must be UTF-8"))?,
        )),
    }
}

/// Where a CLI that declares profiles keeps them: its provider directory.
fn profiles(spec: &super::worker::Worker, home: &Path, config: Option<&Path>) -> PathBuf {
    match config {
        Some(dir) => dir.to_owned(),
        None => home.join(Path::new(spec.profile).parent().unwrap_or(Path::new(""))),
    }
}

/// Whether a sign-in with no profile may run AGENT here: not while the machine has profiles,
/// unless the installation said so with OWN. ac cannot tell whether the person runs that CLI
/// only through a profile, so it never guesses the default sign-in.
fn unprofiled(agent: &str, home: &Path, config: Option<&Path>, own: bool) -> Result<()> {
    let spec = worker(agent).ok_or("Unknown worker CLI")?;
    if !own && spec.profile_arg.is_some() && route::any(&profiles(spec, home, config)) {
        return Err(RouteProblem::Unchosen.into());
    }
    Ok(())
}

/// The profile a new start of AGENT runs, and whether its own sign-in was chosen explicitly.
fn chosen(agent: &str, home: &Path, config: Option<&Path>) -> Result<(Option<String>, bool)> {
    let setting = profile_setting(agent)?;
    let own = setting.as_deref() == Some(route::OWN_SIGN_IN);
    match setting {
        Some(name) if !own => Ok((Some(name), false)),
        _ => unprofiled(agent, home, config, own).map(|()| (None, own)),
    }
}

/// `chosen` for the caller's environment: whether a start from here binds its login.
pub fn profile_choice(agent: &str) -> Result<bool> {
    let (home, config) = profile_paths(agent)?;
    let (profile, own) = chosen(agent, &home, config.as_deref())?;
    Ok(profile.is_some() || own)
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

fn read_identity(
    agent: &str,
    home: &Path,
    config: Option<&Path>,
    profile: Option<&str>,
) -> Result<Identity> {
    read_identity_in(agent, home, config, profile, shell::current().as_deref())
}

/// `read_identity` asking SHELL for a profile's provider key, and nothing else: a service and a
/// pane have different environments, and a key read from one could be missing in the other.
fn read_identity_in(
    agent: &str,
    home: &Path,
    config: Option<&Path>,
    profile: Option<&str>,
    shell: Option<&Path>,
) -> Result<Identity> {
    let spec = worker(agent).ok_or("Unknown worker CLI")?;
    let resolved = match profile {
        None => None,
        Some(_) if spec.profile_arg.is_none() => {
            return Err(format!("{agent} takes no profile; unset its AC_WORKER_PROFILE").into());
        }
        Some(name) => {
            let dir = profiles(spec, home, config);
            Some(route::resolve(&dir, name, &|key| {
                shell::value(shell, home, key)
            })?)
        }
    };
    // A profile billed by another provider is its own account. An unresolved one returned above:
    // nothing falls back to the CLI's default sign-in.
    let (route, secret) = match resolved {
        Some(route::Resolved {
            route,
            billed: Some(billed),
            secret,
        }) => {
            return Ok(Identity {
                account: identity(spec.provider, &Sha256::digest(&billed))?,
                opencode_db: false,
                route: Some(route),
                secret,
            });
        }
        Some(resolved) => (Some(resolved.route), None),
        None => (None, None),
    };
    if agent == "opencode" {
        match go_store::profile(home) {
            go_store::Profile::Legacy => {}
            go_store::Profile::Key(key) => {
                return Ok(Identity::plain(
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
    Ok(Identity {
        account: identity(spec.provider, &digest)?,
        opencode_db: false,
        route,
        secret,
    })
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
    let (profile, _) = chosen(agent, &home, config.as_deref())?;
    Ok(read_identity(agent, &home, config.as_deref(), profile.as_deref())?.account)
}

impl Binding {
    /// Capture the environment of the starter, not the potentially different tmux server.
    pub fn discover(agent: &str) -> Result<Self> {
        let (home, config) = profile_paths(agent)?;
        let path = std::env::var("PATH").map_err(|_| "Missing or non-UTF8 worker PATH")?;
        let choice = chosen(agent, &home, config.as_deref());
        let own = choice.as_ref().is_ok_and(|(_, own)| *own);
        let shell = shell::current();
        let identity = choice.and_then(|(profile, _)| {
            let (config, shell) = (config.as_deref(), shell.as_deref());
            read_identity_in(agent, &home, config, profile.as_deref(), shell)
        });
        // A signed-in CLI the service PATH lost, for example after a Node version switch, is
        // looked up where the person runs it, and then starts with that shell's whole PATH.
        let signed_in = identity
            .as_ref()
            .map_or_else(|e| e.is::<RouteProblem>(), |_| true);
        let (executable, path) = shell::executable(&path, agent)
            .map(|found| (found, path))
            .or_else(|| {
                let path = signed_in
                    .then(|| shell::value(shell.as_deref(), &home, "PATH"))
                    .flatten()?;
                Some((shell::executable(&path, agent)?, path))
            })
            .ok_or("Worker CLI is not installed")?;
        let identity = identity?;
        Ok(Self {
            account: identity.account,
            opencode_db: identity.opencode_db,
            route: identity.route,
            own,
            shell,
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

    /// The configured profile this binding starts, if any.
    pub fn route(&self) -> Option<&Route> {
        self.route.as_ref()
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
        self.checked().map(drop)
    }

    /// `verify`, returning the provider key variable and the value this same reading matched, so
    /// that one reading is both checked and passed to the child. The value is never recorded.
    pub fn checked(&self) -> Result<Option<(String, String)>> {
        let profile = self.route.as_ref().map(|r| r.profile.as_str());
        if profile.is_none() {
            // A profile that appeared since selection is not passed over for the default sign-in.
            unprofiled(&self.agent, &self.home, self.config.as_deref(), self.own)?;
        }
        let (config, shell) = (self.config.as_deref(), self.shell.as_deref());
        let read = read_identity_in(&self.agent, &self.home, config, profile, shell)?;
        if read.account != self.account
            || read.opencode_db != self.opencode_db
            || read.route != self.route
        {
            return Err(format!(
                "The {} login does not match its configured quota account",
                self.agent
            )
            .into());
        }
        Ok(read.secret)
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
mod route_tests;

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
        let id = read_identity("codex", dir.path(), None, None)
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
            own: false,
            shell: None,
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
            read_identity("claude", dir.path(), None, None)
                .unwrap()
                .account,
            "claude:1b746b8b0a0c647f3686"
        );
        assert!(read_identity("muse", dir.path(), None, None).is_err());
        std::fs::create_dir_all(dir.path().join(".config/muse")).unwrap();
        std::fs::write(dir.path().join(".config/muse/auth.json"), "null").unwrap();
        assert!(read_identity("muse", dir.path(), None, None).is_err());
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
        let account = read_identity("claude", dir.path(), Some(&custom), None)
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
            own: false,
            shell: None,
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
