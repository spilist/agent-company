use super::{Result, launch};
use ac_agents::{account::label, worker::WORKERS};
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

pub(super) fn enabled_entry_names(entries: &[Entry], agent: &str, account: &str) -> bool {
    entries
        .iter()
        .any(|entry| entry.agent == agent && entry.enabled && entry.account == account)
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
                profile: None,
                model: None,
                account: String::new(),
                enabled: false,
            });
        }
    }
    Ok((false, all))
}

/// Resolve the user-facing AGENT selector: an exact named entry first, then the CLI registry.
pub(super) fn requested(
    path: &Path,
    requested: &str,
) -> Result<(String, Option<String>, String, Option<String>)> {
    if let Ok(Some(entries)) = configured(path)
        && let Some(entry) = entries.iter().find(|entry| entry.name == requested)
    {
        return Ok((
            entry.agent.clone(),
            entry.profile.clone(),
            entry.name.clone(),
            entry.model.clone(),
        ));
    }
    if ac_agents::worker::worker(requested).is_some() {
        return Ok((requested.to_owned(), None, requested.to_owned(), None));
    }
    Err("AGENT is not a known agent".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn named_entries_need_explicit_distinct_profiles_and_models_are_plain() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("agents.json");
        for bad in [
            r#"[{"name":"codex","agent":"codex","account":"a","enabled":true}]"#,
            r#"[{"name":"a","agent":"codex","profile":"og","account":"a","enabled":true},{"name":"b","agent":"codex","profile":"og","account":"b","enabled":true}]"#,
            r#"[{"name":"a","agent":"codex","profile":"og","account":"a","enabled":true},{"agent":"codex","account":"b","enabled":true}]"#,
            r#"[{"name":"a","agent":"codex","profile":"og","model":"-x","account":"a","enabled":true}]"#,
            r#"[{"name":"opencode","agent":"opencode","profile":"-","model":"m","account":"a","enabled":true}]"#,
            r#"[{"agent":"codex","account":"a","enabled":true},{"agent":"codex","account":"b","enabled":true}]"#,
        ] {
            fs::write(&path, bad).unwrap();
            assert!(configured(&path).is_err(), "{bad}");
        }
        fs::write(
            &path,
            r#"[{"name":"codex","agent":"codex","profile":"-","model":"m","account":"a","enabled":true},{"name":"codex-og","agent":"codex","profile":"og","account":"b","enabled":true}]"#,
        )
        .unwrap();
        let entries = configured(&path).unwrap().unwrap();
        assert_eq!(entries[0].profile.as_deref(), Some("-"));
        assert_eq!(entries[1].model, None);
        let (_, roster) = roster(&path).unwrap();
        assert!(
            roster
                .iter()
                .any(|entry| entry.name == "muse" && !entry.enabled)
        );
    }
}
