use super::{Result, shell};
use serde::{Deserialize, Serialize};
use std::path::Path;
use toml_edit::{DocumentMut, Item};

const OWN: &str = "openai";
const PROVIDER_FIELDS: &[&str] = &[
    "name",
    "base_url",
    "env_key",
    "env_key_instructions",
    "wire_api",
    "request_max_retries",
    "stream_max_retries",
    "stream_idle_timeout_ms",
    "websocket_connect_timeout_ms",
    "supports_websockets",
    "supports_standalone_web_search",
    "capabilities",
    "model_catalog_url",
];

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Route {
    pub profile: String,
    pub provider: String,
    pub readable: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    key: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RouteProblem {
    Profile,
    Auth,
    Own,
    Key,
    Unchosen,
}

impl std::fmt::Display for RouteProblem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Profile => "The configured CLI profile was not found or cannot be read",
            Self::Auth => {
                "The configured CLI profile uses an authentication method other than env_key, which ac cannot bind to an account"
            }
            Self::Own => {
                "The CLI's default sign-in is overridden in config.toml by a profile, provider, endpoint, login or workspace setting, so ac cannot verify it as its own login"
            }
            Self::Key => {
                "The profile's provider key is not readable in this machine's ac vault: import a .env that sets its variable with `ac vault import ac worker-<CLI>` here, on one line, bare or in plain quotes without a backslash"
            }
            Self::Unchosen => {
                "This CLI has profiles on this machine and AC_WORKER_PROFILE_<CLI> names none; set it in the service or tick environment to the profile to run, or to - for the CLI's own sign-in"
            }
        })
    }
}

impl std::error::Error for RouteProblem {}

pub(super) struct Resolved {
    pub route: Route,
    pub billed: Option<Vec<u8>>,
    pub secret: Option<(String, String)>,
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

pub(super) fn own(dir: &Path) -> Result<()> {
    let Some(base) = document(&dir.join("config.toml")).map_err(|_| RouteProblem::Own)? else {
        return Ok(());
    };
    let base = base.as_item();
    if base.get("profile").is_some()
        || base.get("openai_base_url").is_some()
        || base.get("chatgpt_base_url").is_some()
        || base.get("forced_login_method").is_some()
        || base.get("forced_chatgpt_workspace_id").is_some()
    {
        return Err(RouteProblem::Own.into());
    }
    if base
        .get("model_provider")
        .is_some_and(|item| item.as_str() != Some(OWN))
    {
        return Err(RouteProblem::Own.into());
    }
    if let Some(item) = base.get("model_providers") {
        let table = item.as_table_like().ok_or(RouteProblem::Own)?;
        if table.get(OWN).is_some() {
            return Err(RouteProblem::Own.into());
        }
    }
    if base
        .get("cli_auth_credentials_store")
        .is_some_and(|item| item.as_str() != Some("file"))
    {
        return Err(RouteProblem::Own.into());
    }
    Ok(())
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

pub(super) fn resolve(
    dir: &Path,
    name: &str,
    lookup: &dyn Fn(&str) -> Option<String>,
) -> Result<Resolved> {
    if !label(name) {
        return Err(RouteProblem::Profile.into());
    }
    let base = document(&dir.join("config.toml"))?;
    let layer = document(&dir.join(format!("{name}.config.toml")))?;
    let base = base.as_ref().map(DocumentMut::as_item);
    let layer = layer.as_ref().map(DocumentMut::as_item);
    let legacy = base.and_then(|b| b.get("profiles")?.get(name));
    if layer.is_none() && legacy.is_none() {
        return Err(RouteProblem::Profile.into());
    }
    let layers = [layer, legacy, base];
    let setting = |key: &str| layers.iter().flatten().find_map(|item| item.get(key));
    let provider = text(setting("model_provider"))?.unwrap_or(OWN);
    let table = |item: &Item| item.get("model_providers")?.get(provider).cloned();
    let tables: Vec<Item> = [layer, base]
        .into_iter()
        .flatten()
        .filter_map(table)
        .collect();
    let field = |key: &str| tables.iter().find_map(|table| table.get(key));
    let address = text(setting("openai_base_url"))?;
    let mut route = Route {
        profile: name.into(),
        provider: provider.into(),
        readable: provider == OWN && tables.is_empty() && address.is_none(),
        key: None,
    };
    if route.readable {
        return Ok(Resolved {
            route,
            billed: None,
            secret: None,
        });
    }
    if !label(provider) {
        return Err(RouteProblem::Profile.into());
    }
    if provider == OWN || setting("forced_login_method").is_some() {
        return Err(RouteProblem::Auth.into());
    }
    for table in &tables {
        let table = table.as_table_like().ok_or(RouteProblem::Auth)?;
        if table.iter().any(|(key, _)| !PROVIDER_FIELDS.contains(&key)) {
            return Err(RouteProblem::Auth.into());
        }
    }
    let address = text(field("base_url"))?.or(address).unwrap_or_default();
    let mut billed = format!("profile\0{provider}\0{address}\0").into_bytes();
    let variable = text(field("env_key"))?.ok_or(RouteProblem::Auth)?;
    if !shell::variable(variable) {
        return Err(RouteProblem::Profile.into());
    }
    let value = lookup(variable)
        .filter(|v| !v.is_empty())
        .ok_or(RouteProblem::Key)?;
    billed.extend_from_slice(value.as_bytes());
    route.key = Some(variable.into());
    let secret = Some((variable.to_owned(), value));
    Ok(Resolved {
        route,
        billed: Some(billed),
        secret,
    })
}
