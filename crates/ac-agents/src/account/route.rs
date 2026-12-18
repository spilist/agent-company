//! A CLI profile names what bills a start. It is read the way Codex layers it, without running
//! the CLI: `NAME.config.toml`, or the legacy `[profiles.NAME]`, over `config.toml`.
use super::{Result, shell};
use serde::{Deserialize, Serialize};
use std::path::Path;
use toml_edit::{DocumentMut, Item};

/// The provider Codex uses with its own sign-in when a profile names none.
const OWN: &str = "openai";

/// The profile a start runs and who bills it. Only these labels may leave the host.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Route {
    pub profile: String,
    pub provider: String,
    /// The CLI's own sign-in pays, so its usual account and usage reading apply.
    pub readable: bool,
    /// The variable that holds the provider's key. Its value is never recorded.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    key: Option<String>,
}

/// Why a configured profile binds no account. Nothing falls back to the default sign-in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RouteProblem {
    Profile,
    Key,
}

impl std::fmt::Display for RouteProblem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Profile => "The configured CLI profile was not found or cannot be read",
            Self::Key => "The profile's provider key variable is not set",
        })
    }
}

impl std::error::Error for RouteProblem {}

pub(super) struct Resolved {
    pub route: Route,
    /// What identifies a route billed outside the CLI's own sign-in.
    pub billed: Option<Vec<u8>>,
    /// The key variable and the value this reading used, for the child alone.
    pub secret: Option<(String, String)>,
}

/// A name that is safe as a file stem, an argument and a label on another machine.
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

/// Resolves profile NAME in the Codex directory DIR; LOOKUP reads the provider key by variable.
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
    let setting = |key: &str| {
        [layer, legacy, base]
            .into_iter()
            .flatten()
            .find_map(|item| item.get(key))
    };
    let provider = text(setting("model_provider"))?.unwrap_or(OWN);
    let table = [layer, base]
        .into_iter()
        .flatten()
        .find_map(|item| item.get("model_providers")?.get(provider));
    let address = text(setting("openai_base_url"))?;
    let mut route = Route {
        profile: name.into(),
        provider: provider.into(),
        readable: provider == OWN && table.is_none() && address.is_none(),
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
    let address = text(table.and_then(|t| t.get("base_url")))?
        .or(address)
        .unwrap_or_default();
    let mut billed = format!("profile\0{provider}\0{address}\0").into_bytes();
    let mut secret = None;
    if let Some(variable) = text(table.and_then(|t| t.get("env_key")))? {
        if !shell::variable(variable) {
            return Err(RouteProblem::Profile.into());
        }
        let value = lookup(variable)
            .filter(|v| !v.is_empty())
            .ok_or(RouteProblem::Key)?;
        billed.extend_from_slice(value.as_bytes());
        route.key = Some(variable.into());
        secret = Some((variable.to_owned(), value));
    }
    Ok(Resolved {
        route,
        billed: Some(billed),
        secret,
    })
}
