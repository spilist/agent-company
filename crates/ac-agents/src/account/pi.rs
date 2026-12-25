use super::{Identity, ProviderKeys, Result, Route};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::path::Path;

const PROVIDER: &str = "opengateway";
pub const CREDITS_URL: &str = "https://apis.opengateway.ai/v1/credits";
const KEY: &str = "OPENGATEWAY_API_KEY";

fn bounded_json(path: &Path) -> Result<Option<Value>> {
    let metadata = match std::fs::metadata(path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err("Cannot read the Pi configuration".into()),
    };
    if !metadata.is_file() || metadata.len() > 1024 * 1024 {
        return Err("The Pi configuration must be a JSON file no larger than 1 MiB".into());
    }
    let bytes = std::fs::read(path).map_err(|_| "Cannot read the Pi configuration")?;
    serde_json::from_slice(&bytes)
        .map(Some)
        .map_err(|_| "The Pi configuration is not valid JSON".into())
}

pub(super) fn identity(
    home: &Path,
    config: Option<&Path>,
    profile: Option<&str>,
    keys: ProviderKeys,
) -> Result<Identity> {
    if profile.is_some() {
        return Err("pi takes no profile; unset AC_WORKER_PROFILE_PI".into());
    }
    let dir = config
        .map(Path::to_owned)
        .unwrap_or_else(|| home.join(".pi/agent"));
    if let Some(auth) = bounded_json(&dir.join("auth.json"))? {
        if !auth.is_object() {
            return Err("Pi auth.json must be a JSON object".into());
        }
        if auth.get(PROVIDER).is_some() {
            return Err("Pi auth.json overrides the opengateway vault credential; remove its opengateway entry".into());
        }
    }
    let value = keys(home, "codex", KEY)
        .ok_or("Missing OPENGATEWAY_API_KEY in ac vault scope ac worker-codex")?;
    Ok(Identity {
        account: super::identity(PROVIDER, &Sha256::digest(b"worker-codex"))?,
        opencode_db: false,
        route: Some(Route::unreadable("pi", PROVIDER, KEY)),
        secret: Some((KEY.into(), value)),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn returns_the_codex_vault_key_and_refuses_a_stored_override() {
        let dir = tempfile::tempdir().unwrap();
        let config = dir.path().join("pi");
        std::fs::create_dir(&config).unwrap();
        let canary = |_: &Path, agent: &str, key: &str| {
            (agent == "codex" && key == "OPENGATEWAY_API_KEY").then(|| "private-canary".into())
        };
        let read = identity(dir.path(), Some(&config), None, &canary).unwrap();
        assert_eq!(read.account, "opengateway:4933c00c410a3275da81");
        assert!(!read.route.as_ref().unwrap().readable);
        assert_eq!(
            read.secret,
            Some(("OPENGATEWAY_API_KEY".into(), "private-canary".into()))
        );
        assert!(!read.account.contains("private-canary"));
        std::fs::write(
            config.join("auth.json"),
            r#"{"opengateway":{"key":"stored"}}"#,
        )
        .unwrap();
        let called = std::cell::Cell::new(false);
        let refused = |home: &Path, agent: &str, key: &str| {
            called.set(true);
            canary(home, agent, key)
        };
        assert!(
            identity(dir.path(), Some(&config), None, &refused)
                .err()
                .unwrap()
                .to_string()
                .contains("overrides")
        );
        assert!(!called.get());
    }
}
