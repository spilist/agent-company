//! A CLI profile names what bills a start. It is read the way Codex layers it, without running
//! the CLI: `NAME.config.toml`, then the legacy `[profiles.NAME]`, over `config.toml`.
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
    /// Profiles exist here and the installation names none, so which sign-in to run is unknown.
    Unchosen,
}

impl std::fmt::Display for RouteProblem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Profile => "The configured CLI profile was not found or cannot be read",
            Self::Key => {
                "The profile's provider key variable is not exported in a file the login shell reads (.zprofile, .zshenv or .profile; an interactive file such as .zshrc is not read), or SHELL is not set"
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
    /// What identifies a route billed outside the CLI's own sign-in.
    pub billed: Option<Vec<u8>>,
    /// The key variable and the value this reading used, for the child alone.
    pub secret: Option<(String, String)>,
}

/// The setting that chooses the CLI's own sign-in on a machine that also has profiles.
pub(super) const OWN_SIGN_IN: &str = "-";

/// Whether DIR holds a profile: a `NAME.config.toml`, a legacy table or a legacy default.
/// A machine that uses one must say which sign-in ac runs before anything starts there, and a
/// `config.toml` that cannot be read counts, since it may hold one.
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
    // The legacy table is read too: the setting names the profile the person runs, whichever
    // form their Codex takes it in.
    let legacy = base.and_then(|b| b.get("profiles")?.get(name));
    if layer.is_none() && legacy.is_none() {
        return Err(RouteProblem::Profile.into());
    }
    let layers = [layer, legacy, base];
    let setting = |key: &str| layers.iter().flatten().find_map(|item| item.get(key));
    let provider = text(setting("model_provider"))?.unwrap_or(OWN);
    // Codex merges a provider's table key by key, so each field is read through both layers.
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
    let address = text(field("base_url"))?.or(address).unwrap_or_default();
    let mut billed = format!("profile\0{provider}\0{address}\0").into_bytes();
    let mut secret = None;
    if let Some(variable) = text(field("env_key"))? {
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
