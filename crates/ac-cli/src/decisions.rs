use crate::workspace::vault;
use serde_json::{Value, json};
use std::{
    env,
    path::{Path, PathBuf},
    time::Duration,
};

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

#[derive(Debug)]
struct Withheld;

impl std::fmt::Display for Withheld {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("Decisions request withheld by the vault boundary; decide locally")
    }
}

impl std::error::Error for Withheld {}

pub const SLUG: &str = "ac";
pub const DESTINATION: &str = "decisions";
pub const KEY_NAME: &str = "OPENAI_API_KEY";
pub const MODEL: &str = "gpt-6-luna";
pub const DEFAULT_ENDPOINT: &str = "https://api.openai.com/v1/decisions";
pub const INPUT_LIMIT: usize = 32 * 1024;
const TIMEOUT_MS: u64 = 1200;

fn request_error(error: &ureq::Error) -> String {
    match error {
        ureq::Error::StatusCode(status) => format!("Decisions API returned HTTP {status}"),
        ureq::Error::Timeout(_) => "Decisions request timed out".to_owned(),
        ureq::Error::Json(_) => "Decisions API returned invalid JSON".to_owned(),
        _ => "Decisions request failed".to_owned(),
    }
}

pub fn withheld(error: &(dyn std::error::Error + 'static)) -> bool {
    error.downcast_ref::<Withheld>().is_some()
}

fn contains_secret(value: &Value, secret: &str) -> bool {
    match value {
        Value::String(text) => text.contains(secret),
        Value::Array(items) => items.iter().any(|item| contains_secret(item, secret)),
        Value::Object(fields) => fields
            .iter()
            .any(|(name, value)| name.contains(secret) || contains_secret(value, secret)),
        _ => false,
    }
}

fn guard_body(body: &Value, encoded: &[u8], values: &[String]) -> Result<()> {
    for secret in values.iter().filter(|value| !value.is_empty()) {
        if contains_secret(body, secret)
            || (secret.len() <= encoded.len()
                && encoded
                    .windows(secret.len())
                    .any(|window| window == secret.as_bytes()))
        {
            return Err(Withheld.into());
        }
    }
    Ok(())
}

pub fn screen(full: &Value) -> Result<()> {
    let (_, inventory) =
        vault::secret_value_with_inventory_at(&home()?, SLUG, DESTINATION, KEY_NAME)
            .map_err(|_| Withheld)?;
    guard_body(full, &serde_json::to_vec(full)?, &inventory)
}

fn home() -> Result<PathBuf> {
    env::var_os("HOME")
        .map(PathBuf::from)
        .ok_or_else(|| "Missing HOME".into())
}

#[cfg(any(test, feature = "decisions-fixture"))]
static FIXTURE_ENDPOINT: std::sync::OnceLock<String> = std::sync::OnceLock::new();

#[cfg(any(test, feature = "decisions-fixture"))]
#[doc(hidden)]
pub fn fixture_endpoint(url: &str) -> Result<()> {
    let rest = url
        .strip_prefix("http://127.0.0.1:")
        .ok_or("A fixture Decisions receiver must listen on http://127.0.0.1")?;
    let (port, path) = rest.split_once('/').unwrap_or((rest, ""));
    if port.parse::<u16>().is_err() || path.contains(['@', '#', '?']) {
        return Err("A fixture Decisions receiver must listen on http://127.0.0.1".into());
    }
    FIXTURE_ENDPOINT
        .set(url.to_owned())
        .map_err(|_| "A fixture Decisions receiver is already set".into())
}

#[cfg(any(test, feature = "decisions-fixture"))]
fn endpoint() -> &'static str {
    FIXTURE_ENDPOINT
        .get()
        .map_or(DEFAULT_ENDPOINT, String::as_str)
}

#[cfg(not(any(test, feature = "decisions-fixture")))]
fn endpoint() -> &'static str {
    DEFAULT_ENDPOINT
}

pub fn evaluate(input: &Value, questions: &[Value]) -> Result<Value> {
    evaluate_at(&home()?, endpoint(), input, questions)
}

pub fn predicate(input: &Value, name: &str, instructions: &str) -> Result<f64> {
    predicate_at(&home()?, endpoint(), input, name, instructions)
}

fn evaluate_at(home: &Path, endpoint: &str, input: &Value, questions: &[Value]) -> Result<Value> {
    if questions.is_empty() || questions.len() > 400 {
        return Err("Decisions request needs between 1 and 400 questions".into());
    }
    let body = json!({"model": MODEL, "input": input, "questions": questions});
    let encoded = serde_json::to_vec(&body)?;
    if encoded.len() > INPUT_LIMIT {
        return Err("Decisions request exceeds the 32 KiB cost cap".into());
    }
    let (key, inventory) = vault::secret_value_with_inventory_at(home, SLUG, DESTINATION, KEY_NAME)
        .map_err(|_| Withheld)?;
    guard_body(&body, &encoded, &inventory)?;
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_millis(TIMEOUT_MS)))
        .max_redirects(0)
        .build()
        .into();
    let mut response = agent
        .post(endpoint)
        .header("authorization", format!("Bearer {key}"))
        .header("content-type", "application/json")
        .send(encoded)
        .map_err(|error| request_error(&error))?;
    let status = response.status().as_u16();
    if !(200..300).contains(&status) {
        return Err(format!("Decisions API returned HTTP {status}").into());
    }
    Ok(response
        .body_mut()
        .read_json()
        .map_err(|_| "Decisions API returned invalid JSON")?)
}

fn predicate_at(
    home: &Path,
    endpoint: &str,
    input: &Value,
    name: &str,
    instructions: &str,
) -> Result<f64> {
    let questions = [json!({"type": "predicate", "name": name, "instructions": instructions})];
    let response = evaluate_at(home, endpoint, input, &questions)?;
    let answer = response["answers"]
        .as_array()
        .and_then(|answers| answers.iter().find(|answer| answer["name"] == name))
        .ok_or("Decisions response lacks the requested answer")?;
    if answer["type"] == "refusal" {
        return Err("Decisions API refused the question".into());
    }
    answer["probability"]
        .as_f64()
        .filter(|probability| (0.0..=1.0).contains(probability))
        .ok_or_else(|| "Decisions answer lacks a predicate probability".into())
}

#[cfg(test)]
mod tests;
