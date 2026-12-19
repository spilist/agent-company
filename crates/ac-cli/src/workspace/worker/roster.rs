use super::{Result, launch};
use ac_agents::{
    account::{Binding, label},
    worker::WORKERS,
};
use serde::Deserialize;
use std::{collections::HashSet, fs, path::Path};

#[derive(Debug, Clone)]
pub(super) struct Entry {
    pub name: String,
    pub agent: String,
    pub profile: Option<String>,
    pub model: Option<String>,
    pub account: String,
    pub enabled: bool,
    pub explicit_name: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawEntry {
    #[serde(default)]
    name: Option<String>,
    agent: String,
    #[serde(default)]
    profile: Option<String>,
    #[serde(default)]
    model: Option<String>,
    account: String,
    enabled: bool,
}

pub(super) fn discovering(path: &Path) -> Result<bool> {
    if std::env::var_os("AC_WORKER_AGENTS").is_some_and(|v| !v.is_empty()) {
        return Ok(false);
    }
    match fs::symlink_metadata(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(true),
        Err(e) => Err(e.into()),
        Ok(_) => Ok(false),
    }
}

fn valid_profile(value: &str) -> bool {
    value == "-" || label(value)
}

fn parse(raw: RawEntry) -> Result<Entry> {
    let named = raw.name.is_some();
    let name = match raw.name {
        Some(name) if label(&name) => name,
        Some(_) => return Err("Worker names must be nonempty ASCII labels".into()),
        None => {
            if raw.agent.trim().is_empty() {
                return Err("Worker entries need a nonempty agent".into());
            }
            raw.agent.clone()
        }
    };
    if raw.agent.trim().is_empty() || raw.account.trim().is_empty() {
        return Err("Worker entries need nonempty agent and account".into());
    }
    if ac_agents::worker::worker(&raw.agent).is_none() {
        return Err(format!("Unknown worker CLI {} for {name}", raw.agent).into());
    }
    if named && raw.profile.is_none() {
        return Err(format!(
            "Named worker {name} must set profile explicitly; use - for its own sign-in"
        )
        .into());
    }
    if let Some(profile) = raw.profile.as_deref()
        && !valid_profile(profile)
    {
        return Err(format!("Invalid profile for worker {name}").into());
    }
    if let Some(model) = raw.model.as_deref()
        && !launch::plain(model)
    {
        return Err(format!("Invalid model for worker {name}").into());
    }
    if raw.agent == "opencode" && raw.model.is_some() {
        return Err("OpenCode model pair is CLI-scoped; remove model from a named entry".into());
    }
    Ok(Entry {
        name,
        agent: raw.agent,
        profile: raw.profile,
        model: raw.model,
        account: raw.account,
        enabled: raw.enabled,
        explicit_name: named,
    })
}

pub(super) fn configured(path: &Path) -> Result<Option<Vec<Entry>>> {
    if discovering(path)? {
        return Ok(None);
    }
    let bytes = fs::read(path)
        .map_err(|e| format!("Cannot read worker configuration {}: {e}", path.display()))?;
    if bytes.len() > 65536 {
        return Err("Worker configuration exceeds 64 KiB".into());
    }
    let raw: Vec<RawEntry> = serde_json::from_slice(&bytes)?;
    if raw.len() > 128 {
        return Err("Worker configuration exceeds 128 entries".into());
    }
    let entries = raw.into_iter().map(parse).collect::<Result<Vec<_>>>()?;
    let mut names = HashSet::new();
    let mut routes = HashSet::new();
    for entry in &entries {
        if !names.insert(entry.name.clone()) {
            return Err("Worker entries must have distinct names".into());
        }
        if let Some(profile) = &entry.profile
            && !routes.insert((entry.agent.clone(), profile.clone()))
        {
            return Err(format!(
                "Worker entries for {} must name distinct profiles",
                entry.agent
            )
            .into());
        }
    }
    for agent in entries.iter().map(|entry| entry.agent.as_str()) {
        let count = entries.iter().filter(|entry| entry.agent == agent).count();
        if count > 1
            && entries
                .iter()
                .any(|entry| entry.agent == agent && entry.profile.is_none())
        {
            return Err(format!(
                "Worker entries for {agent} must all name distinct explicit profiles"
            )
            .into());
        }
    }
    Ok(Some(entries))
}

pub(super) fn enabled_legacy(entries: &[Entry], agent: &str, account: &str) -> bool {
    entries.iter().any(|entry| {
        entry.name == agent
            && entry.agent == agent
            && entry.profile.is_none()
            && entry.enabled
            && entry.account == account
    })
}

pub(super) fn enabled_for_binding(
    entries: &[Entry],
    name: &str,
    agent: &str,
    account: &str,
    route_profile: Option<&str>,
) -> bool {
    entries.iter().any(|entry| {
        entry.enabled
            && entry.name == name
            && entry.agent == agent
            && entry.account == account
            && match entry.profile.as_deref() {
                None => true,
                Some("-") => route_profile.is_none(),
                Some(profile) => route_profile == Some(profile),
            }
    })
}

pub(super) fn defaults() -> Vec<Entry> {
    WORKERS
        .iter()
        .map(|spec| Entry {
            name: spec.name.into(),
            agent: spec.name.into(),
            profile: None,
            model: None,
            account: String::new(),
            enabled: true,
            explicit_name: false,
        })
        .collect()
}

/// Discovery defaults, or configured entries plus every known CLI not represented by a
/// same-named entry, so unused workers remain visible as disabled.
pub(super) fn roster(path: &Path) -> Result<(bool, Vec<Entry>)> {
    let Some(entries) = configured(path)? else {
        return Ok((true, defaults()));
    };
    let mut all = entries;
    for spec in WORKERS {
        if !all.iter().any(|entry| entry.name == spec.name) {
            all.push(Entry {
                name: spec.name.into(),
                agent: spec.name.into(),
                profile: Some("-".into()),
                model: None,
                account: String::new(),
                enabled: false,
                explicit_name: false,
            });
        }
    }
    Ok((false, all))
}

#[derive(Debug, Clone)]
pub(super) struct Requested {
    pub agent: String,
    pub profile: Option<String>,
    pub name: String,
    pub model: Option<String>,
    pub matched: Option<Entry>,
}

impl Requested {
    pub(super) fn selectors(&self) -> (&str, Option<&str>, &str) {
        (&self.agent, self.profile.as_deref(), &self.name)
    }
}

/// Resolve the user-facing AGENT selector: an exact named entry first, then the CLI registry.
pub(super) fn requested(path: &Path, requested: &str) -> Result<Requested> {
    match configured(path) {
        Ok(Some(entries)) => {
            if let Some(entry) = entries.iter().find(|entry| entry.name == requested) {
                return Ok(Requested {
                    agent: entry.agent.clone(),
                    profile: entry.profile.clone(),
                    name: entry.name.clone(),
                    model: entry.model.clone(),
                    matched: Some(entry.clone()),
                });
            }
        }
        Ok(None) => {}
        Err(error) => {
            if ac_agents::worker::worker(requested).is_none() {
                return Err(error);
            }
            let explicit_own = ac_agents::account::profile_setting(requested)
                .ok()
                .flatten()
                .as_deref()
                == Some("-");
            let profile_error = Binding::discover_profile(
                requested,
                None,
                &crate::workspace::vault::worker_provider_key,
            )
            .err();
            let profile_precedes =
                profile_error.is_some_and(|error| error.is::<ac_agents::account::RouteProblem>());
            if !explicit_own && !profile_precedes {
                return Err(error);
            }
        }
    }
    if ac_agents::worker::worker(requested).is_some() {
        return Ok(Requested {
            agent: requested.to_owned(),
            profile: None,
            name: requested.to_owned(),
            model: None,
            matched: None,
        });
    }
    Err("AGENT is not a known agent".into())
}

#[cfg(test)]
#[path = "roster_tests.rs"]
mod tests;
