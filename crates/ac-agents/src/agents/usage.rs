//! Locate registered sessions and their children, and expose only usage fields.
use crate::Result;
use serde_json::Value;
use std::collections::BTreeSet;

mod discover;
pub use discover::{Discovery, discover};
#[cfg(test)]
use discover::{codex_paths, pi};

mod model;
use model::label;
pub use model::{
    Counts, FileFingerprint, KnownFile, Record, Session, Sessions, Spans, SubagentExpected,
    SubagentResult, file_identity, file_mtime_ns, open_regular_fingerprint, open_unchanged_regular,
};

mod pi_parse;
use pi_parse::{pi_usage, subagent_expected};

pub fn record(cli: &str, id: &str, v: &Value) -> Result<Record> {
    let p = &v["payload"];
    Ok(match (cli, v["type"].as_str()) {
        ("pi", Some("message")) if v["message"]["role"] == "assistant" => {
            let message = &v["message"];
            let usage = &message["usage"];
            let key = message["responseId"]
                .as_str()
                .filter(|key| !key.is_empty())
                .or_else(|| v["id"].as_str())
                .unwrap_or_default();
            if key.is_empty() || usage["input"].as_u64().is_none() {
                return Ok(Record::Gap);
            }
            let counts = ["input", "cacheRead", "cacheWrite", "output"].map(|k| usage[k].as_u64());
            let opens = message["content"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|part| part["type"] == "toolCall" && part["name"] == "subagent")
                .filter_map(|part| {
                    part["id"]
                        .as_str()
                        .filter(|id| !id.is_empty())
                        .map(|id| (id.to_owned(), subagent_expected(part)))
                })
                .collect();
            Record::Message {
                key: key.into(),
                model: label(&message["model"]),
                provider: label(&message["provider"]),
                gap: counts.iter().any(Option::is_none),
                counts,
                opens,
            }
        }
        ("pi", Some("message")) if v["message"]["role"] == "toolResult" => {
            let message = &v["message"];
            if message["toolName"] != "subagent" {
                return Ok(Record::Skip);
            }
            let Some(results) = message["details"]["results"].as_array() else {
                return Ok(Record::Gap);
            };
            let call = message["toolCallId"]
                .as_str()
                .or_else(|| v["id"].as_str())
                .unwrap_or_default();
            let call = (!call.is_empty()).then(|| call.to_owned());
            let mut messages = Vec::new();
            let mut gap = results.is_empty();
            for (index, result) in results.iter().enumerate() {
                if result["provider"].as_str().is_none() {
                    gap = true;
                    continue;
                }
                let usage = &result["usage"];
                let counts =
                    ["input", "cacheRead", "cacheWrite", "output"].map(|key| usage[key].as_u64());
                if counts.iter().all(Option::is_none) || call.is_none() {
                    gap = true;
                    continue;
                }
                if counts.iter().any(Option::is_none) {
                    gap = true;
                }
                if result["status"].as_str() != Some("completed") {
                    gap = true;
                }
                let step = result["step"].as_u64().unwrap_or(index as u64);
                if result["usageComplete"] != true {
                    gap = true;
                }
                let Some(events) = result["usageEvents"]
                    .as_array()
                    .filter(|events| !events.is_empty())
                else {
                    gap = true;
                    continue;
                };
                let mut totals = [Some(0u64); 4];
                let mut identities = BTreeSet::new();
                let mut event_rows = Vec::new();
                for event in events {
                    let Some(id) = event["id"].as_str().filter(|id| !id.is_empty()) else {
                        gap = true;
                        continue;
                    };
                    let Some(at) = event["at"].as_u64().filter(|at| *at > 0) else {
                        gap = true;
                        continue;
                    };
                    let Some(event_model) = event["model"].as_str() else {
                        gap = true;
                        continue;
                    };
                    let Some(event_provider) = event["provider"].as_str() else {
                        gap = true;
                        continue;
                    };
                    let event_counts = ["input", "cacheRead", "cacheWrite", "output"]
                        .map(|key| event[key].as_u64());
                    if event_counts.iter().any(Option::is_none) {
                        gap = true;
                        continue;
                    }
                    let event_counts = event_counts.map(Option::unwrap);
                    if totals.iter_mut().zip(event_counts).any(|(total, value)| {
                        total
                            .and_then(|sum| sum.checked_add(value))
                            .map(|sum| *total = Some(sum))
                            .is_none()
                    }) {
                        gap = true;
                    }
                    if !identities.insert(id) {
                        gap = true;
                        continue;
                    }
                    let event_model = event_model
                        .strip_prefix(&format!("{event_provider}/"))
                        .unwrap_or(event_model);
                    event_rows.push((
                        format!(
                            "{}:{step}:{index}:{id}",
                            call.as_deref().unwrap_or_default()
                        ),
                        label(&Value::String(event_model.into())),
                        label(&Value::String(event_provider.into())),
                        event_counts.map(Some),
                        Some(at),
                    ));
                }
                if totals != counts
                    || result["usage"]["turns"].as_u64() != Some(events.len() as u64)
                {
                    gap = true;
                }
                messages.extend(event_rows);
            }
            let result = Some(SubagentResult {
                mode: message["details"]["mode"]
                    .as_str()
                    .unwrap_or_default()
                    .into(),
                agents: results
                    .iter()
                    .map(|result| result["agent"].as_str().map(str::to_owned))
                    .collect(),
                steps: results
                    .iter()
                    .map(|result| result["step"].as_u64())
                    .collect(),
                terminal_failure: results
                    .last()
                    .and_then(|result| result["status"].as_str())
                    .is_some_and(|status| matches!(status, "failed" | "aborted")),
            });
            if messages.is_empty() {
                Record::Gap
            } else {
                Record::Messages {
                    call,
                    rows: messages,
                    gap,
                    result,
                }
            }
        }
        ("pi", Some("usage")) => pi_usage(v),
        ("pi", Some("compaction" | "branch_summary")) if v["usage"].is_object() => pi_usage(v),
        ("pi", Some("tool_execution_start"))
            if v["toolName"] == "subagent" && v["toolCallId"].is_string() =>
        {
            Record::SubagentStarted(v["toolCallId"].as_str().unwrap_or_default().into(), None)
        }
        ("codex", Some("session_meta")) => {
            if p["id"] != id {
                return Err("session mismatch".into());
            }
            Record::Provider(label(&p["model_provider"]))
        }
        ("codex", Some("turn_context")) => Record::Model(label(&p["model"])),
        ("codex", Some("event_msg")) if p["type"] == "token_count" && !p["info"].is_null() => {
            let u = &p["info"]["total_token_usage"];
            Record::Cumulative(
                [
                    "input_tokens",
                    "cached_input_tokens",
                    "cache_write_input_tokens",
                    "output_tokens",
                ]
                .map(|k| u[k].as_u64()),
            )
        }
        ("claude", Some("assistant")) => {
            let m = &v["message"];
            if v["sessionId"] != id.split('/').next().unwrap_or_default() || !m["id"].is_string() {
                return Ok(Record::Gap);
            }
            let u = &m["usage"];
            Record::Message {
                key: format!("{}:{}", v["requestId"], m["id"]),
                model: label(&m["model"]),
                provider: "anthropic".into(),
                counts: [
                    "input_tokens",
                    "cache_read_input_tokens",
                    "cache_creation_input_tokens",
                    "output_tokens",
                ]
                .map(|k| u[k].as_u64()),
                gap: false,
                opens: Vec::new(),
            }
        }
        ("pi", _) if v["usage"].is_object() => Record::Gap,
        _ => Record::Skip,
    })
}

mod messages;
pub use messages::messages;
#[cfg(test)]
#[path = "usage_tests.rs"]
mod tests;
