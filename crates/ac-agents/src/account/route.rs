use super::route_schema::{PROFILE_KEYS, PROVIDER_FIELDS, ROOT_KEYS, SENSITIVE_KEYS};
use super::{Result, shell};
use serde::{Deserialize, Serialize};
use std::path::Path;
use toml_edit::{DocumentMut, Item};

const OWN: &str = "openai";
const PROVIDER_SELECTORS: &[&str] = &["model_provider", "model_providers"];

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Route {
    pub profile: String,
    pub provider: String,
    pub readable: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    key: Option<String>,
}

impl Route {
    pub(super) fn unreadable(profile: &str, provider: &str, key: &str) -> Self {
        Self {
            profile: profile.into(),
            provider: provider.into(),
            readable: false,
            key: Some(key.into()),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RouteProblem {
    Profile,
    Auth,
    Own,
    Key,
    Unchosen,
    Opengateway,
}

impl std::fmt::Display for RouteProblem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Profile => "The configured CLI profile was not found or cannot be read",
            Self::Auth => {
                "The configured CLI profile uses an authentication method other than env_key, or another provider, endpoint or credential setting ac cannot bind to an account"
            }
            Self::Own => {
                "The CLI's own login route is overridden in config.toml by a profile, provider, endpoint, login or workspace setting, so ac cannot verify it as its own login"
            }
            Self::Key => {
                "The profile's provider key is not readable in this machine's ac vault: import a .env that sets its variable with `ac vault import ac worker-<CLI>` here, on one line, bare or in plain quotes without a backslash"
            }
            Self::Unchosen => {
                "This CLI has profiles on this machine and AC_WORKER_PROFILE_<CLI> names none; set it in the service or tick environment to the profile to run, or to - for the CLI's own sign-in"
            }
            Self::Opengateway => {
                "Opengateway profiles are retired for this CLI; run opengateway as Pi and keep this CLI on its own login or another provider"
            }
        })
    }
}

impl std::error::Error for RouteProblem {}

pub(super) struct Evaluated {
    pub route: Option<Route>,
    pub billed: Option<Vec<u8>>,
    pub secret: Option<(String, String)>,
}

struct Effective {
    base: Option<DocumentMut>,
    layer: Option<DocumentMut>,
    profile: Option<String>,
}

impl Effective {
    fn base_item(&self) -> Option<&Item> {
        self.base.as_ref().map(DocumentMut::as_item)
    }

    fn layer_item(&self) -> Option<&Item> {
        self.layer.as_ref().map(DocumentMut::as_item)
    }

    fn legacy(&self) -> Option<&Item> {
        let name = self.profile.as_deref()?;
        self.base_item()?
            .get("profiles")?
            .as_table_like()?
            .get(name)
    }

    fn setting(&self, key: &str) -> Option<&Item> {
        self.layer_item()
            .and_then(|item| item.get(key))
            .or_else(|| self.legacy().and_then(|item| item.get(key)))
            .or_else(|| self.base_item().and_then(|item| item.get(key)))
    }

    fn provider_tables(&self, provider: &str) -> Vec<Item> {
        [self.layer_item(), self.base_item()]
            .into_iter()
            .flatten()
            .filter_map(|item| item.get("model_providers")?.get(provider).cloned())
            .collect()
    }

    fn has_provider(&self, provider: &str) -> bool {
        [self.layer_item(), self.base_item()]
            .into_iter()
            .flatten()
            .any(|item| {
                item.get("model_providers")
                    .and_then(|map| map.get(provider))
                    .is_some()
            })
    }
}

pub(super) const OWN_SIGN_IN: &str = "-";

pub(super) fn any(dir: &Path) -> bool {
    let layered = std::fs::read_dir(dir).is_ok_and(|entries| {
        entries.flatten().any(|entry| {
            entry
                .file_name()
                .to_str()
                .and_then(|name| name.strip_suffix(".config.toml"))
                .is_some_and(|stem| !stem.is_empty())
        })
    });
    layered
        || document(&dir.join("config.toml")).map_or(true, |base| {
            base.is_some_and(|base| base.get("profile").is_some() || base.get("profiles").is_some())
        })
}

pub fn label(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 64
        && !value.starts_with(['-', '.'])
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_.-".contains(&b))
}

fn document(path: &Path) -> Result<Option<DocumentMut>> {
    let metadata = match std::fs::metadata(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        other => other.map_err(|_| RouteProblem::Profile)?,
    };
    if !metadata.is_file() || metadata.len() > 1024 * 1024 {
        return Err(RouteProblem::Profile.into());
    }
    let text = std::fs::read_to_string(path).map_err(|_| RouteProblem::Profile)?;
    Ok(Some(text.parse().map_err(|_| RouteProblem::Profile)?))
}

fn text(item: Option<&Item>) -> Result<Option<&str>> {
    match item {
        None => Ok(None),
        Some(item) => Ok(Some(item.as_str().ok_or(RouteProblem::Profile)?)),
    }
}

fn effective(dir: &Path, profile: Option<&str>) -> Result<Effective> {
    let profile_none = profile.is_none();
    let shape = if profile_none {
        RouteProblem::Own
    } else {
        RouteProblem::Profile
    };
    let base = document(&dir.join("config.toml")).map_err(|_| shape)?;
    if let Some(base) = base.as_ref() {
        let table = base.as_item().as_table_like().ok_or(shape)?;
        if table.iter().any(|(key, _)| !ROOT_KEYS.contains(&key)) {
            return Err(shape.into());
        }
        if let Some(profiles) = base.as_item().get("profiles")
            && profiles.as_table_like().is_none()
        {
            return Err(shape.into());
        }
    }
    let layer = match profile {
        None => None,
        Some(name) => {
            if !label(name) {
                return Err(RouteProblem::Profile.into());
            }
            let layer = document(&dir.join(format!("{name}.config.toml")))?;
            if let Some(layer) = layer.as_ref() {
                let item = layer.as_item();
                let table = item.as_table_like().ok_or(RouteProblem::Profile)?;
                if table.iter().any(|(key, _)| {
                    !ROOT_KEYS.contains(&key) || key == "profile" || key == "profiles"
                }) {
                    return Err(RouteProblem::Profile.into());
                }
            }
            let mut legacy_present = false;
            if let Some(base) = base.as_ref()
                && let Some(profiles) = base.as_item().get("profiles")
            {
                let table = profiles.as_table_like().ok_or(RouteProblem::Profile)?;
                if let Some(legacy) = table.get(name) {
                    let legacy = legacy.as_table_like().ok_or(RouteProblem::Profile)?;
                    if legacy.iter().any(|(key, _)| !PROFILE_KEYS.contains(&key)) {
                        return Err(RouteProblem::Profile.into());
                    }
                    legacy_present = true;
                }
            }
            if layer.is_none() && !legacy_present {
                return Err(RouteProblem::Profile.into());
            }
            layer
        }
    };
    Ok(Effective {
        base,
        layer,
        profile: profile.map(str::to_owned),
    })
}

pub(super) fn evaluate(
    dir: &Path,
    profile: Option<&str>,
    lookup: &dyn Fn(&str) -> Option<String>,
) -> Result<Evaluated> {
    let profile_none = profile.is_none();
    let shape = if profile_none {
        RouteProblem::Own
    } else {
        RouteProblem::Profile
    };
    let provider_error = if profile_none {
        RouteProblem::Own
    } else {
        RouteProblem::Auth
    };
    let effective = effective(dir, profile)?;
    if profile_none
        && effective
            .base_item()
            .and_then(|base| base.get("profile"))
            .is_some()
    {
        return Err(RouteProblem::Own.into());
    }
    for item in [effective.layer_item(), effective.base_item()]
        .into_iter()
        .flatten()
    {
        if let Some(providers) = item.get("model_providers") {
            let providers = providers.as_table_like().ok_or(provider_error)?;
            for (_, provider) in providers.iter() {
                let provider = provider.as_table_like().ok_or(provider_error)?;
                if provider
                    .iter()
                    .any(|(key, _)| !PROVIDER_FIELDS.contains(&key))
                {
                    return Err(provider_error.into());
                }
            }
        }
    }
    let provider = match effective.setting("model_provider") {
        None => OWN,
        Some(item) => item.as_str().ok_or(shape)?,
    };
    if !label(provider) {
        return Err(shape.into());
    }
    let tables = effective.provider_tables(provider);
    let store_bad = effective
        .setting("cli_auth_credentials_store")
        .is_some_and(|item| item.as_str() != Some("file"));
    let other_sensitive = SENSITIVE_KEYS
        .iter()
        .filter(|key| !PROVIDER_SELECTORS.contains(key) && **key != "cli_auth_credentials_store")
        .any(|key| effective.setting(key).is_some());
    let own_ok = provider == OWN
        && tables.is_empty()
        && !other_sensitive
        && !store_bad
        && !effective.has_provider(OWN);
    if own_ok {
        return Ok(Evaluated {
            route: effective.profile.as_ref().map(|name| Route {
                profile: name.clone(),
                provider: OWN.into(),
                readable: true,
                key: None,
            }),
            billed: None,
            secret: None,
        });
    }
    if profile_none {
        return Err(RouteProblem::Own.into());
    }
    if provider == OWN {
        return Err(RouteProblem::Auth.into());
    }
    if other_sensitive || store_bad || effective.has_provider(OWN) {
        return Err(RouteProblem::Auth.into());
    }
    let field = |key: &str| tables.iter().find_map(|table| table.get(key));
    let address = text(field("base_url"))
        .map_err(|_| provider_error)?
        .unwrap_or_default();
    let normalized = address.trim().to_ascii_lowercase();
    let host = normalized
        .split_once("://")
        .map(|(_, rest)| rest)
        .and_then(|rest| rest.split(['/', '?', '#']).next())
        .and_then(|authority| authority.rsplit('@').next())
        .and_then(|authority| authority.split(':').next());
    if host.is_some_and(|host| host.trim_end_matches('.') == "apis.opengateway.ai") {
        return Err(RouteProblem::Opengateway.into());
    }
    let mut billed = format!("profile\0{provider}\0{address}\0").into_bytes();
    let variable = text(field("env_key"))
        .map_err(|_| provider_error)?
        .ok_or(RouteProblem::Auth)?;
    if !shell::variable(variable) {
        return Err(provider_error.into());
    }
    if variable == "OPENGATEWAY_API_KEY" {
        return Err(RouteProblem::Opengateway.into());
    }
    let value = lookup(variable)
        .filter(|value| !value.is_empty())
        .ok_or(RouteProblem::Key)?;
    billed.extend_from_slice(value.as_bytes());
    let route = effective.profile.as_ref().map(|name| Route {
        profile: name.clone(),
        provider: provider.into(),
        readable: false,
        key: Some(variable.into()),
    });
    Ok(Evaluated {
        route,
        billed: Some(billed),
        secret: Some((variable.to_owned(), value)),
    })
}

/// A survey can identify the daemon's account even if the starter cannot launch it.
pub fn profile_account_for(
    agent: &str,
    profile: Option<&str>,
    keys: super::ProviderKeys,
) -> Result<String> {
    let (home, config) = super::profile_paths(agent)?;
    let setting = super::explicit_setting(agent, profile)?;
    let (profile, _) = super::profile_and_own_sign_in(agent, &home, config.as_deref(), setting)?;
    Ok(super::read_identity(agent, &home, config.as_deref(), profile.as_deref(), keys)?.account)
}
