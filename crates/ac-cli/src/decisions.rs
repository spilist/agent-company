use crate::workspace::vault;
use serde_json::{Value, json};
use std::{
    env,
    path::{Path, PathBuf},
    time::Duration,
};
use time::{OffsetDateTime, format_description::well_known::Rfc3339};

mod recognize;

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

#[derive(Debug)]
struct Withheld;

impl std::fmt::Display for Withheld {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("Decisions request withheld by the vault boundary; decide locally")
    }
}

impl std::error::Error for Withheld {}

#[derive(Debug)]
struct Off;

impl std::fmt::Display for Off {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("Decisions sending is off, or the text is older than its start")
    }
}

impl std::error::Error for Off {}

pub const SLUG: &str = "ac";
pub const DESTINATION: &str = "decisions";
pub const KEY_NAME: &str = "OPENAI_API_KEY";
pub const MODEL: &str = "gpt-6-luna";
pub const DEFAULT_ENDPOINT: &str = "https://api.openai.com/v1/decisions";
pub const INPUT_LIMIT: usize = 32 * 1024;
const TIMEOUT_MS: u64 = 1200;
const SCREEN_LIMIT: usize = 512 * 1024;
/// Sending is on only while this file under HOME holds the word `on`.
pub const SWITCH: &str = ".config/agent-company/decisions-send";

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

fn strings<'a>(value: &'a Value, out: &mut Vec<&'a str>) {
    match value {
        Value::String(text) => out.push(text),
        Value::Array(items) => items.iter().for_each(|item| strings(item, out)),
        Value::Object(fields) => {
            for (name, value) in fields {
                out.push(name);
                strings(value, out);
            }
        }
        _ => {}
    }
}

fn guard_body(body: &Value, encoded: &[u8], values: &[String]) -> Result<()> {
    if encoded.len() > SCREEN_LIMIT {
        return Err(Withheld.into());
    }
    let mut parts = Vec::new();
    strings(body, &mut parts);
    let encoded = std::str::from_utf8(encoded)?;
    parts.push(encoded);
    if recognize::found(&parts.join("\n"), values) {
        return Err(Withheld.into());
    }
    Ok(())
}

/// When sending was turned on: the change time of the switch file, or none while it is off.
/// Turning it off and on again moves this time, so text written in between stays unsent.
pub fn sending_since() -> Option<OffsetDateTime> {
    sending_since_at(&home().ok()?)
}

fn sending_since_at(home: &Path) -> Option<OffsetDateTime> {
    use std::{io::Read, os::unix::fs::MetadataExt};
    let path = home.join(SWITCH);
    if !path.symlink_metadata().ok()?.is_file() {
        return None;
    }
    let mut file = std::fs::File::open(path).ok()?;
    let mut text = String::new();
    file.by_ref().take(16).read_to_string(&mut text).ok()?;
    let meta = file.metadata().ok()?;
    let changed = i128::from(meta.ctime()) * 1_000_000_000 + i128::from(meta.ctime_nsec());
    (text.trim() == "on").then(|| OffsetDateTime::from_unix_timestamp_nanos(changed).ok())?
}

/// Whether text written at `at` (RFC 3339) may be sent. An unreadable time may not.
pub fn written_after(at: &str, since: OffsetDateTime) -> bool {
    OffsetDateTime::parse(at, &Rfc3339).is_ok_and(|at| at > since)
}

pub fn screen(full: &Value) -> Result<()> {
    sending_since().ok_or(Off)?;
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

/// `oldest` is when the oldest text in `input` was written (RFC 3339).
pub fn evaluate(input: &Value, oldest: &str, questions: &[Value]) -> Result<Value> {
    evaluate_at(&home()?, endpoint(), input, oldest, questions)
}

pub fn predicate(input: &Value, oldest: &str, name: &str, instructions: &str) -> Result<f64> {
    predicate_at(&home()?, endpoint(), input, oldest, name, instructions)
}

fn evaluate_at(
    home: &Path,
    endpoint: &str,
    input: &Value,
    oldest: &str,
    questions: &[Value],
) -> Result<Value> {
    let allowed = || sending_since_at(home).is_some_and(|since| written_after(oldest, since));
    if questions.is_empty() || questions.len() > 400 {
        return Err("Decisions request needs between 1 and 400 questions".into());
    }
    let body = json!({"model": MODEL, "input": input, "questions": questions});
    let encoded = serde_json::to_vec(&body)?;
    if encoded.len() > INPUT_LIMIT {
        return Err("Decisions request exceeds the 32 KiB cost cap".into());
    }
    if !allowed() {
        return Err(Off.into());
    }
    let (key, inventory) = vault::secret_value_with_inventory_at(home, SLUG, DESTINATION, KEY_NAME)
        .map_err(|_| Withheld)?;
    guard_body(&body, &encoded, &inventory)?;
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_millis(TIMEOUT_MS)))
        .max_redirects(0)
        .build()
        .into();
    if !allowed() {
        return Err(Off.into());
    }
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
    oldest: &str,
    name: &str,
    instructions: &str,
) -> Result<f64> {
    let questions = [json!({"type": "predicate", "name": name, "instructions": instructions})];
    let response = evaluate_at(home, endpoint, input, oldest, &questions)?;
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
