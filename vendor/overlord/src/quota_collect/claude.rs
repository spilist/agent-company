use std::path::Path;

use serde_json::{Value, json};

use super::transport::{RpcStep, curl_json, rpc};
use super::{Env, load_json, new_account, window};

fn window_from(usage: &Value, key: &str, label: &str, now_ms: u64) -> Option<Value> {
    let item = &usage[key];
    if !item.is_object() {
        return None;
    }
    let used = item["used_percentage"]
        .as_f64()
        .or_else(|| item["utilization"].as_f64());
    let found = window(label, used, &item["resets_at"])?;
    let fresh = found["resets_at"]
        .as_u64()
        .is_none_or(|s| s.saturating_mul(1000) > now_ms);
    fresh.then_some(found)
}

fn claude_windows(usage: &Value, now_ms: u64) -> Vec<Value> {
    ["5h", "7d"]
        .into_iter()
        .filter_map(|label| {
            let key = if label == "5h" { "five_hour" } else { "seven_day" };
            window_from(usage, key, label, now_ms)
        })
        .collect()
}

fn claude_model_windows(usage: &Value, now_ms: u64) -> Value {
    let mut out = serde_json::Map::new();
    if let Some(keys) = usage.as_object() {
        for key in keys.keys() {
            let Some(model) = key.strip_prefix("seven_day_") else {
                continue;
            };
            if model.is_empty()
                || !model.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
            {
                continue;
            }
            if let Some(found) = window_from(usage, key, "7d", now_ms) {
                out.insert(model.to_owned(), Value::Array(vec![found]));
            }
        }
    }
    Value::Object(out)
}

fn claude_captured_usage(env: &Env, native_id: Option<&str>) -> Option<(Value, u64)> {
    let nid = native_id?;
    let captured = load_json(&env.home.join(".overlord/claude-quotas.json"));
    if captured["account_id"].as_str() != Some(nid) || !captured["rate_limits"].is_object() {
        return None;
    }
    let caps = &captured["rate_limits"];
    let present = ["five_hour", "seven_day"]
        .iter()
        .filter(|k| caps[**k].is_object())
        .count();
    let fresh = claude_windows(caps, env.now_ms);
    if fresh.is_empty() || fresh.len() != present {
        return None;
    }
    Some((caps.clone(), captured["updated_at"].as_u64().unwrap_or(0)))
}

fn claude_cached_usage(config: &Value, native_id: Option<&str>) -> Option<(Value, u64)> {
    let nid = native_id?;
    let cached = &config["cachedUsageUtilization"];
    if cached["accountUuid"].as_str() != Some(nid) || !cached["utilization"].is_object() {
        return None;
    }
    let at = cached["fetchedAtMs"].as_u64().filter(|&n| n > 0)?;
    Some((cached["utilization"].clone(), at))
}

struct ClaudeSources<'a> {
    config: &'a Value,
    pi: &'a Value,
    native_id: Option<&'a str>,
}

fn resolve_claude_usage(
    env: &Env,
    sources: &ClaudeSources<'_>,
    out: &mut Value,
    run_rpc: impl FnOnce(&Path) -> Option<Value>,
    run_oauth: impl FnOnce(&str) -> Option<Value>,
) -> Option<Value> {
    if let Some((u, at)) = claude_captured_usage(env, sources.native_id) {
        out["updated_at"] = json!(at);
        return Some(u);
    }
    let bin = env.executable("claude");
    if let Some(u) = bin.as_deref().and_then(run_rpc).or_else(|| {
        sources.pi["access"]
            .as_str()
            .filter(|s| !s.is_empty())
            .and_then(run_oauth)
    }) {
        return Some(u);
    }
    let cached = claude_cached_usage(sources.config, sources.native_id).map(|(u, at)| {
        out["updated_at"] = json!(at);
        u
    });
    if bin.is_none() && sources.native_id.is_some() {
        out["error"] = super::missing_cli("claude");
    } else if cached.is_some() {
        out["error"] = json!("cached");
    }
    cached
}

pub(super) fn claude_with<R, O>(env: &Env, run_rpc: R, run_oauth: O) -> Option<Value>
where
    R: FnOnce(&Path) -> Option<Value>,
    O: FnOnce(&str) -> Option<Value>,
{
    let config = load_json(&env.claude_json());
    let native = &config["oauthAccount"];
    let native_obj = native.as_object().is_some_and(|m| !m.is_empty());
    let native_id = native["accountUuid"].as_str().filter(|s| !s.is_empty());
    let pi_auth = load_json(&env.pi_home.join("auth.json"));
    let pi = &pi_auth["anthropic"];
    let pi_obj = pi.as_object().is_some_and(|m| !m.is_empty());
    if !native_obj && !pi_obj {
        return None;
    }
    let mut out = new_account("claude", native_id.unwrap_or("subscription"), env.now_ms);
    let sources = ClaudeSources {
        config: &config,
        pi,
        native_id,
    };
    let usage = resolve_claude_usage(env, &sources, &mut out, run_rpc, run_oauth);
    let windows = usage
        .as_ref()
        .map(|u| claude_windows(u, env.now_ms))
        .unwrap_or_default();
    if windows.is_empty() && (out["error"].is_null() || out["error"] == "cached") {
        out["error"] = json!("usage unavailable");
    }
    out["windows"] = Value::Array(windows);
    out["model_windows"] = usage
        .as_ref()
        .map(|u| claude_model_windows(u, env.now_ms))
        .unwrap_or_else(|| json!({}));
    Some(out)
}

fn is_control_response(v: &Value, id: &str) -> bool {
    v["type"].as_str() == Some("control_response") && v["response"]["request_id"].as_str() == Some(id)
}

fn claude_rpc(env: &Env, bin: &Path) -> Option<Value> {
    const ARGS: &[&str] = &[
        "-p",
        "--input-format",
        "stream-json",
        "--output-format",
        "stream-json",
        "--verbose",
        "--no-session-persistence",
        "--settings",
        r#"{"disableAllHooks":true}"#,
        "--mcp-config",
        r#"{"mcpServers":{}}"#,
        "--strict-mcp-config",
    ];
    let reqs: [RpcStep; 2] = [
        (
            json!({"type": "control_request", "request_id": "init", "request": {"subtype": "initialize", "skip_behaviors": true}}),
            Some(|v| is_control_response(v, "init")),
        ),
        (
            json!({"type": "control_request", "request_id": "usage", "request": {"subtype": "get_usage", "skip_behaviors": true}}),
            Some(|v| is_control_response(v, "usage")),
        ),
    ];
    let resp = rpc(env, bin, ARGS, &reqs).ok()?;
    let limits = &resp["response"]["response"]["rate_limits"];
    limits.is_object().then(|| limits.clone())
}

pub(super) fn claude(env: &Env) -> Option<Value> {
    claude_with(
        env,
        |bin| claude_rpc(env, bin),
        |token| {
            curl_json(
                "https://api.anthropic.com/api/oauth/usage",
                token,
                &["anthropic-beta: oauth-2025-04-20"],
            )
            .ok()
        },
    )
}
