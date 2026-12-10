use crate::Result;
use std::path::Path;

/// Resolve a local transcript for this exact session under the controller's configured
/// provider directory. Request-supplied values never select the trusted root.
pub fn local_path(session: &str, input: &Path) -> Result<std::path::PathBuf> {
    let configured = std::env::var_os("CLAUDE_CONFIG_DIR").filter(|value| !value.is_empty());
    let home = std::env::var_os("HOME");
    let projects = projects_root(
        home.as_deref().map(Path::new),
        configured.as_deref().map(Path::new),
    )?;
    local_path_under(&projects, session, input)
}

pub(super) fn projects_root(
    home: Option<&Path>,
    configured: Option<&Path>,
) -> Result<std::path::PathBuf> {
    let root = match configured {
        Some(root) if root.is_absolute() => root.to_path_buf(),
        Some(_) => return Err("Provider configuration directory must be absolute".into()),
        None => home.ok_or("Home directory is unavailable")?.join(".claude"),
    };
    Ok(root.join("projects"))
}

pub(super) fn local_path_under(
    projects: &Path,
    session: &str,
    input: &Path,
) -> Result<std::path::PathBuf> {
    if session.is_empty()
        || !session
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-')
    {
        return Err("Invalid provider session identity".into());
    }
    let projects = projects.canonicalize()?;
    let candidate = input.canonicalize()?;
    if !candidate.starts_with(projects)
        || candidate.file_name().and_then(|name| name.to_str())
            != Some(format!("{session}.jsonl").as_str())
    {
        return Err("Transcript is outside the registered provider session".into());
    }
    Ok(candidate)
}
