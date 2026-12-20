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

mod agy;
pub use agy::LoginRequired;
#[path = "../../../vendor/overlord/src/quota_collect/go_store.rs"]
mod go_store;
pub use go_store::GO_METERS;
mod free_exhausted;
mod pi;
mod route;
mod route_schema;
mod shell;
pub use route::{Route, RouteProblem, label};
mod review;
mod setting;
pub use setting::{environment_setting, profile_setting};

mod period;
pub use period::display_period;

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

pub type ProviderKeys<'a> = &'a dyn Fn(&Path, &str, &str) -> Option<String>;
pub type Setting<'a> = &'a dyn Fn(&str) -> Result<Option<String>>;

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
    values: Setting,
) -> Result<(Option<String>, bool)> {
    let setting = profile_setting(agent, values)?;
    let own = setting.as_deref() == Some(route::OWN_SIGN_IN);
    match setting {
        Some(name) if !own => Ok((Some(name), false)),
        _ => default_sign_in_allowed(agent, home, config, own).map(|()| (None, own)),
    }
}

pub fn start_binds_its_login(agent: &str) -> Result<bool> {
    start_binds_its_login_with(agent, &environment_setting)
}

pub fn start_binds_its_login_with(agent: &str, values: Setting) -> Result<bool> {
    if agent == "pi" {
        if profile_setting(agent, values)?.is_some() {
            return Err("pi takes no profile; unset AC_WORKER_PROFILE_PI".into());
        }
        return Ok(true);
    }
    let (home, config) = profile_paths(agent)?;
    let (profile, own) = profile_and_own_sign_in(agent, &home, config.as_deref(), values)?;
    let profile_arg = worker(agent).is_some_and(|spec| spec.profile_arg.is_some());
    Ok(profile.is_some() || own || profile_arg || agent == "agy")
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
    read_identity_at(agent, home, config, profile, keys, None, None)
}

fn read_identity_at(
    agent: &str,
    home: &Path,
    config: Option<&Path>,
    profile: Option<&str>,
    keys: ProviderKeys,
    executable: Option<&Path>,
    path: Option<&str>,
) -> Result<Identity> {
    let spec = worker(agent).ok_or("Unknown worker CLI")?;
    if agent == "pi" {
        return pi::identity(home, config, profile, keys);
    }
    if spec.name == "agy" {
        if profile.is_some() {
            return Err(format!("{agent} takes no profile; unset its AC_WORKER_PROFILE").into());
        }
        return agy::identity(home, executable, path);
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
    profile_account_with(agent, keys, &environment_setting)
}

pub fn profile_account_with(agent: &str, keys: ProviderKeys, values: Setting) -> Result<String> {
    let (home, config) = profile_paths(agent)?;
    let (profile, _) = profile_and_own_sign_in(agent, &home, config.as_deref(), values)?;
    Ok(read_identity(agent, &home, config.as_deref(), profile.as_deref(), keys)?.account)
}

impl Binding {
    /// Capture the environment of the starter, not the potentially different tmux server.
    pub fn discover(agent: &str, keys: ProviderKeys) -> Result<Self> {
        Self::discover_with(agent, keys, &environment_setting)
    }

    pub fn discover_with(agent: &str, keys: ProviderKeys, values: Setting) -> Result<Self> {
        let (home, config) = profile_paths(agent)?;
        let mut path = std::env::var("PATH").map_err(|_| "Missing or non-UTF8 worker PATH")?;
        if agent == "agy" {
            let (profile, own) = profile_and_own_sign_in(agent, &home, config.as_deref(), values)?;
            if profile.is_some() {
                return Err(
                    format!("{agent} takes no profile; unset its AC_WORKER_PROFILE").into(),
                );
            }
            let mut executable = shell::executable(&path, agent);
            if executable.is_none()
                && let Some(login) = shell::login_path(&home)
                && let Some(found) = shell::executable(&login, agent)
            {
                path = login;
                executable = Some(found);
            }
            let executable = executable.ok_or("Worker CLI is not installed")?;
            let identity = read_identity_at(
                agent,
                &home,
                config.as_deref(),
                profile.as_deref(),
                keys,
                Some(&executable),
                Some(&path),
            )?;
            return Ok(Self {
                account: identity.account,
                opencode_db: false,
                route: identity.route,
                own_sign_in_chosen: own,
                agent: agent.into(),
                home,
                config,
                executable: Some(executable),
                path: Some(path),
            });
        }
        let choice = profile_and_own_sign_in(agent, &home, config.as_deref(), values);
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

    pub fn pi_root(&self) -> Result<PathBuf> {
        if self.agent != "pi" {
            return Err("Only a Pi binding has a Pi directory".into());
        }
        Ok(self
            .config
            .clone()
            .unwrap_or_else(|| self.home.join(".pi/agent")))
    }

    pub fn executable(&self, agent: &str) -> Result<PathBuf> {
        if self.agent != agent {
            return Err("Worker CLI changed after selection".into());
        }
        Ok(self
            .executable
            .clone()
            .unwrap_or_else(|| PathBuf::from(agent)))
    }

    pub fn command(&self, agent: &str) -> Result<Command> {
        let mut cmd = Command::new(&self.executable(agent)?);
        cmd.env_clear().current_dir(&self.home);
        self.apply(&mut cmd);
        Ok(cmd)
    }

    /// Re-read immediately before spawning: a login may have changed since selection.
    pub fn verify(&self, keys: ProviderKeys) -> Result<()> {
        self.verified_provider_key(keys).map(drop)
    }

    pub fn verified_provider_key(&self, keys: ProviderKeys) -> Result<Option<(String, String)>> {
        let profile = (self.agent != "pi")
            .then(|| self.route.as_ref().map(|r| r.profile.as_str()))
            .flatten();
        let config = self.config.as_deref();
        if profile.is_none() {
            default_sign_in_allowed(&self.agent, &self.home, config, self.own_sign_in_chosen)?;
        }
        let read = read_identity_at(
            &self.agent,
            &self.home,
            config,
            profile,
            keys,
            self.executable.as_deref(),
            self.path.as_deref(),
        )?;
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
        if self.agent == "agy" {
            command.env(agy::FORCE_FILE, "1");
            return;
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
mod route_pi_tests;

#[cfg(test)]
mod own_tests;

#[cfg(test)]
mod schema_tests;

#[cfg(test)]
#[path = "account_tests.rs"]
mod tests;
