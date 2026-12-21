use super::{Identity, ProviderKeys, Result, Route};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::path::Path;

const PROVIDER: &str = "opengateway";
pub const MODEL: &str = "deepseek/deepseek-v4.1-flash-eco";
pub const CREDITS_URL: &str = "https://apis.opengateway.ai/v1/credits";
const BASE_URL: &str = "https://apis.opengateway.ai/v1";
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
    let models = bounded_json(&dir.join("models.json"))?
        .ok_or("Pi models.json is missing; run `ac worker install-pi`")?;
    let providers = models
        .get("providers")
        .and_then(Value::as_object)
        .ok_or("Pi models.json must contain one provider")?;
    if providers.len() != 1 || !providers.contains_key(PROVIDER) {
        return Err(format!("Pi models.json must contain only the {PROVIDER} provider").into());
    }
    let provider = providers
        .get(PROVIDER)
        .and_then(Value::as_object)
        .ok_or("Pi has no opengateway provider")?;
    if provider.get("api").and_then(Value::as_str) != Some("openai-completions")
        || provider.get("baseUrl").and_then(Value::as_str) != Some(BASE_URL)
        || provider.get("apiKey").and_then(Value::as_str) != Some("$OPENGATEWAY_API_KEY")
    {
        return Err("Pi opengateway must use openai-completions, the documented endpoint and $OPENGATEWAY_API_KEY".into());
    }
    let models = provider
        .get("models")
        .and_then(Value::as_array)
        .ok_or("Pi opengateway has no model list")?;
    if models.len() != 1 || models[0].get("id").and_then(Value::as_str) != Some(MODEL) {
        return Err(format!("Pi opengateway must contain only {MODEL}").into());
    }
    if models[0]
        .get("api")
        .and_then(Value::as_str)
        .is_some_and(|api| api != "openai-completions")
        || models[0]
            .get("baseUrl")
            .and_then(Value::as_str)
            .is_some_and(|url| url != BASE_URL)
    {
        return Err("Pi model overrides must not change the reviewed API or endpoint".into());
    }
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
    use serde_json::json;

    #[test]
    fn reads_only_the_reviewed_provider_and_returns_the_codex_vault_key() {
        let dir = tempfile::tempdir().unwrap();
        let config = dir.path().join("pi");
        std::fs::create_dir(&config).unwrap();
        std::fs::write(
            config.join("models.json"),
            json!({"providers":{"opengateway":{
                "api":"openai-completions",
                "baseUrl":"https://apis.opengateway.ai/v1",
                "apiKey":"$OPENGATEWAY_API_KEY",
                "models":[{"id":"deepseek/deepseek-v4.1-flash-eco"}]
            }}})
            .to_string(),
        )
        .unwrap();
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
            json!({"opengateway":{"key":"stored"}}).to_string(),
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
