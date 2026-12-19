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
mod route_schema;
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    route: Option<Route>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    own_sign_in_chosen: bool,
}

const PI_PROVIDER: &str = "opengateway";
const PI_MODEL: &str = "deepseek/deepseek-v4.1-flash-eco";
const PI_BASE_URL: &str = "https://apis.opengateway.ai/v1";
const PI_KEY: &str = "OPENGATEWAY_API_KEY";

pub type ProviderKeys<'a> = &'a dyn Fn(&Path, &str, &str) -> Option<String>;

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

fn profile_directory(spec: &super::worker::Worker, home: &Path, config: Option<&Path>) -> PathBuf {
    match config {
        Some(dir) => dir.to_owned(),
        None => home.join(Path::new(spec.profile).parent().unwrap_or(Path::new(""))),
    }
}

fn default_sign_in_allowed(
    agent: &str,
    home: &Path,
    config: Option<&Path>,
    own: bool,
) -> Result<()> {
    let spec = worker(agent).ok_or("Unknown worker CLI")?;
    if !own && spec.profile_arg.is_some() && route::any(&profile_directory(spec, home, config)) {
        return Err(RouteProblem::Unchosen.into());
    }
    if spec.profile_arg.is_some() {
        route::evaluate(&profile_directory(spec, home, config), None, &|_| None)?;
    }
    Ok(())
}

fn profile_and_own_sign_in(
    agent: &str,
    home: &Path,
    config: Option<&Path>,
) -> Result<(Option<String>, bool)> {
    let setting = profile_setting(agent)?;
    let own = setting.as_deref() == Some(route::OWN_SIGN_IN);
    match setting {
        Some(name) if !own => Ok((Some(name), false)),
        _ => default_sign_in_allowed(agent, home, config, own).map(|()| (None, own)),
    }
}

pub fn start_binds_its_login(agent: &str) -> Result<bool> {
    if agent == "pi" {
        if profile_setting(agent)?.is_some() {
            return Err("pi takes no profile; unset AC_WORKER_PROFILE_PI".into());
        }
        return Ok(true);
    }
    let (home, config) = profile_paths(agent)?;
    let (profile, own) = profile_and_own_sign_in(agent, &home, config.as_deref())?;
    let profile_arg = worker(agent).is_some_and(|spec| spec.profile_arg.is_some());
    Ok(profile.is_some() || own || profile_arg)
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
    keys: ProviderKeys,
) -> Result<Identity> {
    let spec = worker(agent).ok_or("Unknown worker CLI")?;
    if agent == "pi" {
        return pi_identity(home, config, profile, keys);
    }
    let profile = match profile {
        None => {
            if spec.profile_arg.is_some() {
                route::evaluate(&profile_directory(spec, home, config), None, &|_| None)?;
            }
            None
        }
        Some(_) if spec.profile_arg.is_none() => {
            return Err(format!("{agent} takes no profile; unset its AC_WORKER_PROFILE").into());
        }
        Some(name) => {
            let dir = profile_directory(spec, home, config);
            let outcome =
                route::evaluate(&dir, Some(name), &|variable| keys(home, agent, variable))?;
            if let Some(billed) = outcome.billed {
                return Ok(Identity {
                    account: identity(spec.provider, &Sha256::digest(&billed))?,
                    opencode_db: false,
                    route: outcome.route,
                    secret: outcome.secret,
                });
            }
            outcome.route
        }
    };
    let route = profile;
    let secret = None;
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

fn bounded_json(path: &Path) -> Result<Option<Value>> {
    let metadata = match std::fs::metadata(path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err("Cannot read the Pi configuration".into()),
    };
    if !metadata.is_file() || metadata.len() > 1024 * 1024 {
        return Err("The Pi configuration must be a JSON file no larger than 1 MiB".into());
    }
    let bytes = std::fs::read(path).map_err(|_| "Cannot read the Pi configuration")?;
    serde_json::from_slice(&bytes)
        .map(Some)
        .map_err(|_| "The Pi configuration is not valid JSON".into())
}

fn pi_identity(
    home: &Path,
    config: Option<&Path>,
    profile: Option<&str>,
    keys: ProviderKeys,
) -> Result<Identity> {
    if profile.is_some() {
        return Err("pi takes no profile; unset AC_WORKER_PROFILE_PI".into());
    }
    let dir = config
        .map(Path::to_owned)
        .unwrap_or_else(|| home.join(".pi/agent"));
    let models = bounded_json(&dir.join("models.json"))?
        .ok_or("Pi models.json is missing; run `ac worker install-pi`")?;
    let providers = models
        .get("providers")
        .and_then(Value::as_object)
        .ok_or("Pi models.json must contain one provider")?;
    if providers.len() != 1 || !providers.contains_key(PI_PROVIDER) {
        return Err(format!("Pi models.json must contain only the {PI_PROVIDER} provider").into());
    }
    let provider = providers
        .get(PI_PROVIDER)
        .and_then(Value::as_object)
        .ok_or("Pi has no opengateway provider")?;
    if provider.get("api").and_then(Value::as_str) != Some("openai-completions")
        || provider.get("baseUrl").and_then(Value::as_str) != Some(PI_BASE_URL)
        || provider.get("apiKey").and_then(Value::as_str) != Some("$OPENGATEWAY_API_KEY")
    {
        return Err("Pi opengateway must use openai-completions, the documented endpoint and $OPENGATEWAY_API_KEY".into());
    }
    let models = provider
        .get("models")
        .and_then(Value::as_array)
        .ok_or("Pi opengateway has no model list")?;
    if models.len() != 1 || models[0].get("id").and_then(Value::as_str) != Some(PI_MODEL) {
        return Err(format!("Pi opengateway must contain only {PI_MODEL}").into());
    }
    if let Some(auth) = bounded_json(&dir.join("auth.json"))? {
        if !auth.is_object() {
            return Err("Pi auth.json must be a JSON object".into());
        }
        if auth.get(PI_PROVIDER).is_some() {
            return Err("Pi auth.json overrides the opengateway vault credential; remove its opengateway entry".into());
        }
    }
    let value = keys(home, "codex", PI_KEY)
        .ok_or("Missing OPENGATEWAY_API_KEY in ac vault scope ac worker-codex")?;
    Ok(Identity {
        account: identity(PI_PROVIDER, &Sha256::digest(b"worker-codex"))?,
        opencode_db: false,
        route: None,
        secret: Some((PI_KEY.into(), value)),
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
        "pi" => nonempty_absolute(
            std::env::var_os("PI_CODING_AGENT_DIR"),
            "PI_CODING_AGENT_DIR",
        )?,
        _ => None,
    };
    Ok((home, config))
}

/// A survey can identify the daemon's account even if the starter cannot launch it.
pub fn profile_account(agent: &str, keys: ProviderKeys) -> Result<String> {
    let (home, config) = profile_paths(agent)?;
    let (profile, _) = profile_and_own_sign_in(agent, &home, config.as_deref())?;
    Ok(read_identity(agent, &home, config.as_deref(), profile.as_deref(), keys)?.account)
}

impl Binding {
    /// Capture the environment of the starter, not the potentially different tmux server.
    pub fn discover(agent: &str, keys: ProviderKeys) -> Result<Self> {
        let (home, config) = profile_paths(agent)?;
        let path = std::env::var("PATH").map_err(|_| "Missing or non-UTF8 worker PATH")?;
        let choice = profile_and_own_sign_in(agent, &home, config.as_deref());
        let own_sign_in_chosen = choice.as_ref().is_ok_and(|(_, own)| *own);
        let identity = choice.and_then(|(profile, _)| {
            read_identity(agent, &home, config.as_deref(), profile.as_deref(), keys)
        });
        let signed_in = identity
            .as_ref()
            .map_or_else(|e| e.is::<RouteProblem>(), |_| true);
        let (executable, path) = shell::executable(&path, agent)
            .map(|found| (found, path))
            .or_else(|| {
                let path = signed_in.then(|| shell::login_path(&home)).flatten()?;
                Some((shell::executable(&path, agent)?, path))
            })
            .ok_or("Worker CLI is not installed")?;
        let identity = identity?;
        Ok(Self {
            account: identity.account,
            opencode_db: identity.opencode_db,
            route: identity.route,
            own_sign_in_chosen,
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
    pub fn verify(&self, keys: ProviderKeys) -> Result<()> {
        self.verified_provider_key(keys).map(drop)
    }

    pub fn verified_provider_key(&self, keys: ProviderKeys) -> Result<Option<(String, String)>> {
        let profile = self.route.as_ref().map(|r| r.profile.as_str());
        let config = self.config.as_deref();
        if profile.is_none() {
            default_sign_in_allowed(&self.agent, &self.home, config, self.own_sign_in_chosen)?;
        }
        let read = read_identity(&self.agent, &self.home, config, profile, keys)?;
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
            "pi" => "PI_CODING_AGENT_DIR",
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
fn no_keys(_: &Path, _: &str, _: &str) -> Option<String> {
    None
}

#[cfg(test)]
mod route_tests;

#[cfg(test)]
mod own_tests;

#[cfg(test)]
mod schema_tests;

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

    #[test]
    fn pi_reads_only_the_reviewed_provider_and_returns_the_codex_vault_key() {
        let dir = tempfile::tempdir().unwrap();
        let config = dir.path().join("pi");
        std::fs::create_dir(&config).unwrap();
        std::fs::write(
            config.join("models.json"),
            json!({"providers":{"opengateway":{
                "api":"openai-completions",
                "baseUrl":"https://apis.opengateway.ai/v1",
                "apiKey":"$OPENGATEWAY_API_KEY",
                "models":[{"id":"deepseek/deepseek-v4.1-flash-eco"}]
            }}})
            .to_string(),
        )
        .unwrap();
        let canary = |_: &Path, agent: &str, key: &str| {
            (agent == "codex" && key == "OPENGATEWAY_API_KEY").then(|| "private-canary".into())
        };
        let read = pi_identity(dir.path(), Some(&config), None, &canary).unwrap();
        assert_eq!(read.account, "opengateway:4933c00c410a3275da81");
        assert_eq!(
            read.secret,
            Some(("OPENGATEWAY_API_KEY".into(), "private-canary".into()))
        );
        assert!(!read.account.contains("private-canary"));

        std::fs::write(
            config.join("auth.json"),
            json!({"opengateway":{"key":"stored"}}).to_string(),
        )
        .unwrap();
        let called = std::cell::Cell::new(false);
        let refused = |home: &Path, agent: &str, key: &str| {
            called.set(true);
            canary(home, agent, key)
        };
        assert!(
            pi_identity(dir.path(), Some(&config), None, &refused)
                .err()
                .unwrap()
                .to_string()
                .contains("overrides")
        );
        assert!(!called.get());
    }
}
