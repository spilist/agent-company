use super::Result;
use std::{env, fs, path::PathBuf};

/// The controller publishes one route per owing main and conversation. Never guess when
/// more than one controller claims the same thread.
pub(super) fn read(thread: &str) -> Result<(String, String)> {
    match (
        env::var("AC_WORKSPACE_ENDPOINT"),
        env::var("AC_SESSION_CREDENTIAL"),
    ) {
        (Ok(endpoint), Ok(credential)) => return Ok((endpoint, credential)),
        (Err(env::VarError::NotPresent), Err(env::VarError::NotPresent)) => {}
        _ => {
            return Err(
                "Set both AC_WORKSPACE_ENDPOINT and AC_SESSION_CREDENTIAL, or neither".into(),
            );
        }
    }
    crate::journal::store::validate_key(thread)?;
    let runtime = env::var_os("XDG_RUNTIME_DIR")
        .filter(|v| !v.is_empty())
        .ok_or("No reply route; set AC_WORKSPACE_ENDPOINT and AC_SESSION_CREDENTIAL")?;
    let dir = PathBuf::from(runtime)
        .join("agent-company/replies")
        .join(thread);
    let entries = fs::read_dir(dir)
        .map_err(|_| "No reply route; set AC_WORKSPACE_ENDPOINT and AC_SESSION_CREDENTIAL")?;
    let mut route = None;
    for entry in entries {
        let contents = fs::read_to_string(entry?.path())?;
        let (endpoint, credential) = contents
            .trim_end()
            .split_once('\n')
            .ok_or("Invalid reply route")?;
        if endpoint.is_empty() || credential.is_empty() || credential.contains('\n') {
            return Err("Invalid reply route".into());
        }
        if route.is_some() {
            return Err(
                "Ambiguous reply route; set AC_WORKSPACE_ENDPOINT and AC_SESSION_CREDENTIAL".into(),
            );
        }
        route = Some((endpoint.to_owned(), credential.to_owned()));
    }
    route
        .ok_or_else(|| "No reply route; set AC_WORKSPACE_ENDPOINT and AC_SESSION_CREDENTIAL".into())
}
