use super::now;
use crate::workspace::worker::rotation_generated as rules;
use ac_agents::account::CREDITS_URL;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::time::Duration;

const LIMIT: usize = 64 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(in crate::workspace::worker) enum Error {
    Unauthorized,
    Suspended,
    Unavailable,
    Invalid,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(in crate::workspace::worker) struct ModelCredit {
    pub models: Vec<String>,
    pub remaining_micros: i64,
    pub expires_at: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(in crate::workspace::worker) enum Enforcement {
    Hard,
    Soft,
    None,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(in crate::workspace::worker) struct SpendWindow {
    pub limit_micros: i64,
    pub spent_micros: i64,
    pub remaining_micros: i64,
    pub resets_at: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(in crate::workspace::worker) struct SpendingLimit {
    pub enforcement: Enforcement,
    pub daily: Option<SpendWindow>,
    pub weekly: Option<SpendWindow>,
    pub monthly: Option<SpendWindow>,
    pub as_of: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(in crate::workspace::worker) enum KeyStatus {
    Active,
    Suspended,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(in crate::workspace::worker) enum SuspensionReason {
    InsufficientBalance,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(in crate::workspace::worker) struct Snapshot {
    pub currency: String,
    pub balance_micros: i64,
    pub credit_limit_micros: Option<i64>,
    pub available_balance_micros: i64,
    pub model_credits: Vec<ModelCredit>,
    pub key_status: KeyStatus,
    pub suspension_reason: Option<SuspensionReason>,
    pub spending_limit: Option<SpendingLimit>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(in crate::workspace) struct Reading {
    pub(in crate::workspace::worker) observed_at: u64,
    pub(in crate::workspace::worker) error: Option<Error>,
    pub(in crate::workspace::worker) snapshot: Option<Snapshot>,
}

impl Reading {
    pub fn fresh(&self, now: u64) -> bool {
        rules::reading_fresh(self.observed_at, now, None)
    }

    fn usable_snapshot(&self, now: u64) -> Option<&Snapshot> {
        if self.error.is_some() || !self.fresh(now) {
            return None;
        }
        let snapshot = self.snapshot.as_ref()?;
        Some(snapshot).filter(|s| {
            s.key_status == KeyStatus::Active
                && !s.spending_limit.as_ref().is_some_and(|limit| {
                    limit.enforcement == Enforcement::Hard
                        && [&limit.daily, &limit.weekly, &limit.monthly]
                            .into_iter()
                            .flatten()
                            .any(|w| w.remaining_micros <= 0)
                })
        })
    }

    pub(in crate::workspace::worker) fn has_balance(&self, now: u64) -> Option<bool> {
        if self.error.is_some() || !self.fresh(now) {
            return None;
        }
        if self.usable_snapshot(now).is_none() {
            return Some(false);
        }
        let snapshot = self.snapshot.as_ref()?;
        Some(
            snapshot.available_balance_micros > 0
                || snapshot
                    .model_credits
                    .iter()
                    .any(|c| c.remaining_micros > 0 && c.expires_at > now),
        )
    }

    pub(in crate::workspace::worker) fn allows_model(&self, model: &str, now: u64) -> Option<bool> {
        let snapshot = self.usable_snapshot(now)?;
        if snapshot.available_balance_micros > 0 {
            return Some(true);
        }
        Some(snapshot.model_credits.iter().any(|credit| {
            credit.remaining_micros > 0
                && credit.expires_at > now
                && credit.models.iter().any(|pattern| applies(pattern, model))
        }))
    }

    fn failed(observed_at: u64, error: Error) -> Self {
        Self {
            observed_at,
            error: Some(error),
            snapshot: None,
        }
    }
}

pub(in crate::workspace::worker) fn collect(key: Option<&str>) -> Reading {
    observe(CREDITS_URL, key, now)
}

fn observe(url: &str, key: Option<&str>, clock: impl FnOnce() -> u64) -> Reading {
    let Some(key) = key else {
        return Reading::failed(clock(), Error::Unavailable);
    };
    match retrieve(url, key) {
        Ok(bytes) => match parse_snapshot(&bytes) {
            Some(snapshot) => Reading {
                observed_at: clock(),
                error: None,
                snapshot: Some(snapshot),
            },
            None => Reading::failed(clock(), Error::Invalid),
        },
        Err(error) => Reading::failed(clock(), error),
    }
}

fn retrieve(url: &str, key: &str) -> Result<Vec<u8>, Error> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .max_redirects(0)
        .http_status_as_error(false)
        .timeout_global(Some(Duration::from_secs(8)))
        .build()
        .into();
    let mut response = agent
        .get(url)
        .header("Authorization", format!("Bearer {key}"))
        .call()
        .map_err(|_| Error::Unavailable)?;
    match response.status().as_u16() {
        200 => response
            .body_mut()
            .with_config()
            .limit(LIMIT as u64)
            .read_to_vec()
            .map_err(|_| Error::Invalid),
        401 => Err(Error::Unauthorized),
        403 => Err(Error::Suspended),
        503 => Err(Error::Unavailable),
        _ => Err(Error::Unavailable),
    }
}

fn parse_snapshot(bytes: &[u8]) -> Option<Snapshot> {
    if bytes.len() > LIMIT {
        return None;
    }
    let value: Value = serde_json::from_slice(bytes).ok()?;
    if private_token(bytes) {
        return None;
    }
    let object = value.as_object()?;
    if object.get("object")?.as_str()? != "credits" || object.get("currency")?.as_str()? != "USD" {
        return None;
    }
    let balance_micros = micros(object.get("balance")?)?;
    let credit_limit_micros = match object.get("credit_limit")? {
        Value::Null => None,
        value => Some(micros(value)?),
    };
    if credit_limit_micros.is_some_and(|limit| limit < 0) {
        return None;
    }
    let available_balance_micros = micros(object.get("available_balance")?)?;
    if available_balance_micros
        != balance_micros.checked_add(credit_limit_micros.unwrap_or_default())?
    {
        return None;
    }
    let credits = object.get("model_credits")?.as_array()?;
    if credits.len() > 128 {
        return None;
    }
    let mut model_credits = Vec::new();
    for credit in credits {
        let credit = credit.as_object()?;
        let patterns = match credit.get("models") {
            Some(Value::Array(patterns)) => patterns,
            _ => return None,
        };
        if patterns.is_empty() {
            continue;
        }
        if patterns.len() > 16 {
            return None;
        }
        let mut models = Vec::new();
        for pattern in patterns {
            match pattern.as_str() {
                Some(pattern) if !pattern.is_empty() && pattern.len() <= 128 => {
                    models.push(pattern.to_owned());
                }
                _ => return None,
            }
        }
        let remaining_micros = micros(credit.get("remaining")?)?;
        if remaining_micros < 0 {
            return None;
        }
        let expires_at = iso_ms(credit.get("expires_at")?.as_str()?)?;
        model_credits.push(ModelCredit {
            models,
            remaining_micros,
            expires_at,
        });
    }
    let key = object.get("key")?.as_object()?;
    let key_status = match key.get("status")?.as_str()? {
        "active" => KeyStatus::Active,
        "suspended" => KeyStatus::Suspended,
        _ => return None,
    };
    let suspension_reason = match key.get("suspension_reason")? {
        Value::Null => None,
        value => match value.as_str()? {
            "insufficient_balance" => Some(SuspensionReason::InsufficientBalance),
            _ => return None,
        },
    };
    if key_status == KeyStatus::Active && suspension_reason.is_some() {
        return None;
    }
    let spending_limit = match key.get("spending_limit")? {
        Value::Null => None,
        value => Some(parse_spending(value)?),
    };
    Some(Snapshot {
        currency: "USD".into(),
        balance_micros,
        credit_limit_micros,
        available_balance_micros,
        model_credits,
        key_status,
        suspension_reason,
        spending_limit,
    })
}

fn parse_spending(value: &Value) -> Option<SpendingLimit> {
    let object = value.as_object()?;
    let enforcement = match object.get("enforcement")?.as_str()? {
        "hard" => Enforcement::Hard,
        "soft" => Enforcement::Soft,
        "none" => Enforcement::None,
        _ => return None,
    };
    Some(SpendingLimit {
        enforcement,
        daily: parse_window(object.get("daily")?)?,
        weekly: parse_window(object.get("weekly")?)?,
        monthly: parse_window(object.get("monthly")?)?,
        as_of: iso_ms(object.get("as_of")?.as_str()?)?,
    })
}

fn parse_window(value: &Value) -> Option<Option<SpendWindow>> {
    if value.is_null() {
        return Some(None);
    }
    let object = value.as_object()?;
    let limit_micros = micros(object.get("limit")?)?;
    let spent_micros = micros(object.get("spent")?)?;
    let remaining_micros = micros(object.get("remaining")?)?;
    if limit_micros < 0
        || spent_micros < 0
        || remaining_micros < 0
        || remaining_micros != 0i64.max(limit_micros.checked_sub(spent_micros)?)
    {
        return None;
    }
    Some(Some(SpendWindow {
        limit_micros,
        spent_micros,
        remaining_micros,
        resets_at: iso_ms(object.get("resets_at")?.as_str()?)?,
    }))
}

fn applies(pattern: &str, model: &str) -> bool {
    pattern == model
        || pattern
            .strip_suffix('*')
            .filter(|prefix| prefix.ends_with('/'))
            .is_some_and(|prefix| model.starts_with(prefix) && model.len() > prefix.len())
}

fn private_token(bytes: &[u8]) -> bool {
    let (mut start, mut escaped) = (None, false);
    for (index, &byte) in bytes.iter().enumerate() {
        match start {
            None if byte == b'"' => start = Some(index),
            Some(_) if escaped => escaped = false,
            Some(_) if byte == b'\\' => escaped = true,
            Some(open) if byte == b'"' => {
                if serde_json::from_slice::<String>(&bytes[open..=index])
                    .is_ok_and(|text| text.starts_with("$serde_json::private::"))
                {
                    return true;
                }
                start = None;
            }
            _ => {}
        }
    }
    false
}

fn micros(value: &Value) -> Option<i64> {
    if !value.is_number() {
        return None;
    }
    parse_micros(&value.to_string())
}

fn parse_micros(raw: &str) -> Option<i64> {
    let (negative, rest) = match raw.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, raw),
    };
    let (whole, fraction) = match rest.split_once('.') {
        Some((whole, fraction)) => (whole, fraction),
        None => (rest, ""),
    };
    if whole.is_empty()
        || !whole.bytes().all(|byte| byte.is_ascii_digit())
        || fraction.len() > 6
        || !fraction.bytes().all(|byte| byte.is_ascii_digit())
    {
        return None;
    }
    let whole: i128 = whole.parse().ok()?;
    let mut fraction_value: i128 = 0;
    for byte in fraction.bytes() {
        fraction_value = fraction_value * 10 + i128::from(byte - b'0');
    }
    for _ in fraction.len()..6 {
        fraction_value *= 10;
    }
    let magnitude = whole.checked_mul(1_000_000)?.checked_add(fraction_value)?;
    i64::try_from(if negative { -magnitude } else { magnitude }).ok()
}

fn iso_ms(raw: &str) -> Option<u64> {
    let time =
        time::OffsetDateTime::parse(raw, &time::format_description::well_known::Rfc3339).ok()?;
    let nanos = time.unix_timestamp_nanos();
    if nanos < 0 {
        return None;
    }
    u64::try_from(nanos / 1_000_000).ok()
}

#[cfg(test)]
#[path = "credit_tests.rs"]
mod tests;
