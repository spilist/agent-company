use super::{
    BTreeMap, LIMIT, Result, WORKER_KEY_DESTINATION_PREFIX, WORKER_KEY_SLUG, decode, hidden, io,
    json, names, sealed, settings, valid_name,
};
use std::{io::Write, time::Duration};

pub(super) fn run(slug: &str, destination: &str, wanted: &[String]) -> Result<bool> {
    let mut fresh = BTreeMap::new();
    for name in wanted {
        if !valid_name(name) || fresh.insert(name.as_str(), String::new()).is_some() {
            return Err("Names must be distinct valid .env names".into());
        }
    }
    if slug == WORKER_KEY_SLUG && destination.starts_with(WORKER_KEY_DESTINATION_PREFIX) {
        return Err(
            "Destinations of ac that begin with worker- hold one plain provider key; use import"
                .into(),
        );
    }
    let mut prompt = hidden::Prompt::start()?;
    for name in wanted {
        let value = prompt.read(name)?;
        if value.trim().is_empty() {
            return Err(format!("{name} was empty; nothing changed").into());
        }
        let line = format!("{name}={}\n", hidden::encode(&value));
        if settings(line.as_bytes())?[name.as_str()].one_line != Some(value.as_str()) {
            return Err(format!(
                "{name} must be one line without a backslash or both quote kinds; nothing changed"
            )
            .into());
        }
        fresh.insert(name.as_str(), value);
    }
    prompt.restore()?;
    let vault = if prompt.interactive() {
        sealed::Vault::open_unless(slug, destination, &mut || prompt.cancelled(hidden::STEP))?
    } else {
        sealed::Vault::open(slug, destination, true)?
    };
    let old = if vault.exists() {
        vault.read()?
    } else {
        Vec::new()
    };
    let mut merged = BTreeMap::new();
    if !old.is_empty() {
        for name in settings(&old)?.keys() {
            let value = decode(&old, name)?.ok_or("Vault setting is not a readable value")?;
            merged.insert((*name).to_owned(), value);
        }
    }
    for (name, value) in &fresh {
        merged.insert((*name).to_owned(), value.clone());
    }
    if merged.len() > 128 {
        return Err("Expected at most 128 unique .env names".into());
    }
    let document: String = merged
        .iter()
        .map(|(name, value)| format!("{name}={}\n", hidden::encode(value)))
        .collect();
    for (name, value) in &merged {
        if decode(document.as_bytes(), name)?.as_deref() != Some(value.as_str()) {
            return Err(format!("{name} would not read back; nothing changed").into());
        }
    }
    if document.len() > LIMIT {
        return Err("The settings would exceed 1 MiB; nothing changed".into());
    }
    let settings = names(document.as_bytes(), false)?;
    if prompt.cancelled(Duration::ZERO) {
        return Err(hidden::CANCELLED.into());
    }
    vault.replace(Some(document.as_bytes()))?;
    drop(vault);
    if writeln!(
        io::stdout().lock(),
        "{}",
        json!({"slug":slug,"destination":destination,"settings":settings})
    )
    .is_err()
    {
        // A retry after verified replacement could overwrite a later update.
        let _ = writeln!(
            io::stderr(),
            "Settings saved, but the readiness receipt could not be written."
        );
    }
    Ok(true)
}
