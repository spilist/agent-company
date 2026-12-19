use super::{
    API_BASE_ENV, CLIENT_ID, CLIENT_SECRET, DEFAULT_API_BASE, Result, VAULT_DESTINATION, VAULT_SLUG,
};
use crate::workspace::vault;
use serde_json::Value;
use std::{env, fmt, path::Path, time::Duration};

const API_LIMIT: u64 = 4 * 1024 * 1024;

pub struct Credentials {
    client_id: String,
    client_secret: String,
}

#[derive(Debug)]
pub enum Failure {
    Refused(String),
    Uncertain(String),
}

impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Refused(message) | Self::Uncertain(message) => f.write_str(message),
        }
    }
}

impl std::error::Error for Failure {}

pub fn read_credentials(home: &Path) -> Result<Option<Credentials>> {
    let id = vault::optional_setting(home, VAULT_SLUG, VAULT_DESTINATION, CLIENT_ID)?;
    let secret = vault::optional_setting(home, VAULT_SLUG, VAULT_DESTINATION, CLIENT_SECRET)?;
    match (id, secret) {
        (Some(client_id), Some(client_secret)) => Ok(Some(Credentials {
            client_id,
            client_secret,
        })),
        _ => Ok(None),
    }
}

fn agent(seconds: u64) -> ureq::Agent {
    ureq::Agent::config_builder()
        .max_redirects(0)
        .http_status_as_error(false)
        .timeout_global(Some(Duration::from_secs(seconds)))
        .build()
        .into()
}

fn base() -> String {
    env::var(API_BASE_ENV)
        .ok()
        .filter(|base| !base.trim().is_empty())
        .unwrap_or_else(|| DEFAULT_API_BASE.to_owned())
        .trim_end_matches('/')
        .to_owned()
}

fn body(mut response: ureq::http::Response<ureq::Body>) -> std::result::Result<Vec<u8>, Failure> {
    response
        .body_mut()
        .with_config()
        .limit(API_LIMIT)
        .read_to_vec()
        .map_err(|_| Failure::Uncertain("Tailscale response body could not be read".into()))
}

pub fn token(credentials: &Credentials) -> std::result::Result<String, Failure> {
    let url = format!("{}/api/v2/oauth/token", base());
    let response = agent(20)
        .post(&url)
        .send_form([
            ("client_id", credentials.client_id.as_str()),
            ("client_secret", credentials.client_secret.as_str()),
            ("grant_type", "client_credentials"),
        ])
        .map_err(|_| Failure::Uncertain("Tailscale OAuth token request did not complete".into()))?;
    let status = response.status().as_u16();
    if !response.status().is_success() {
        return Err(if status >= 500 {
            Failure::Uncertain(format!(
                "Tailscale OAuth token request failed with HTTP {status}"
            ))
        } else {
            Failure::Refused(format!(
                "Tailscale OAuth token request failed with HTTP {status}"
            ))
        });
    }
    let bytes = body(response)?;
    let value: Value = serde_json::from_slice(&bytes)
        .map_err(|_| Failure::Uncertain("Tailscale OAuth token response was not JSON".into()))?;
    let token = value
        .get("access_token")
        .and_then(Value::as_str)
        .filter(|token| {
            !token.is_empty() && token.len() <= 4096 && !token.chars().any(|c| c.is_control())
        })
        .ok_or_else(|| Failure::Uncertain("Tailscale OAuth response had no usable token".into()))?;
    Ok(token.to_owned())
}

pub struct Acl {
    pub policy: Value,
    pub etag: String,
}

pub fn get_acl(access_token: &str) -> std::result::Result<Acl, Failure> {
    let url = format!("{}/api/v2/tailnet/-/acl", base());
    let response = agent(30)
        .get(&url)
        .header("authorization", &format!("Bearer {access_token}"))
        .header("accept", "application/json")
        .call()
        .map_err(|_| Failure::Uncertain("Tailscale policy request did not complete".into()))?;
    let status = response.status().as_u16();
    if !response.status().is_success() {
        return Err(if status >= 500 {
            Failure::Uncertain(format!("Tailscale policy read failed with HTTP {status}"))
        } else {
            Failure::Refused(format!("Tailscale policy read failed with HTTP {status}"))
        });
    }
    let etag = response
        .headers()
        .get("etag")
        .and_then(|value| value.to_str().ok())
        .map(str::to_owned)
        .filter(|etag| super::policy::validate_etag(etag).is_ok())
        .ok_or_else(|| Failure::Refused("Tailscale policy response had no usable ETag".into()))?;
    let bytes = body(response)?;
    let policy: Value = serde_json::from_slice(&bytes)
        .map_err(|_| Failure::Uncertain("Tailscale policy response was not JSON".into()))?;
    if !policy.is_object() {
        return Err(Failure::Refused(
            "Tailscale policy response was not a JSON object".into(),
        ));
    }
    Ok(Acl { policy, etag })
}

pub enum Posted {
    Success,
    Conflict,
    Refused(String),
    Uncertain(String),
}

pub fn post_acl(access_token: &str, base_etag: &str, policy: &Value) -> Posted {
    let url = format!("{}/api/v2/tailnet/-/acl", base());
    let response = match agent(30)
        .post(&url)
        .header("authorization", &format!("Bearer {access_token}"))
        .header("if-match", base_etag)
        .header("accept", "application/json")
        .send_json(policy)
    {
        Ok(response) => response,
        Err(_) => {
            return Posted::Uncertain(
                "Tailscale policy update did not complete; outcome unknown".into(),
            );
        }
    };
    let status = response.status().as_u16();
    match status {
        200..=299 => Posted::Success,
        412 => Posted::Conflict,
        400..=499 => Posted::Refused(format!(
            "Tailscale policy update was refused with HTTP {status}"
        )),
        _ => Posted::Uncertain(format!(
            "Tailscale policy update returned HTTP {status}; outcome unknown"
        )),
    }
}
