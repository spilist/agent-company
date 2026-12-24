use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Duration;

use serde_json::{Value, json};

use super::{Env, load_json, new_account, window};

fn bucket_label<'a>(group: &'a Value, item: &'a Value) -> &'a str {
    let raw = item["display_name"]
        .as_str()
        .or_else(|| item["name"].as_str())
        .or_else(|| group["name"].as_str())
        .unwrap_or("quota");
    match raw {
        "Weekly Limit Remaining" => "7d",
        "Five Hour Limit Remaining" => "5h",
        other => other,
    }
}

fn google_bucket_window(item: &Value, label: &str) -> Option<Value> {
    let remaining = item["remaining_fraction"]
        .as_f64()
        .or_else(|| item["remainingFraction"].as_f64())
        .filter(|r| (0.0..=1.0).contains(r))?;
    let reset = if !item["reset_time"].is_null() {
        &item["reset_time"]
    } else {
        &item["resetTime"]
    };
    window(label, Some(100.0 * (1.0 - remaining)), reset)
}

fn named_group<'a>(groups: &'a Value, name: &str) -> Option<&'a Value> {
    let all = groups
        .as_array()
        .map_or_else(|| std::slice::from_ref(groups), Vec::as_slice);
    let mut matches = all.iter().filter(|g| {
        g["name"]
            .as_str()
            .is_some_and(|found| found.trim().eq_ignore_ascii_case(name))
    });
    let group = matches.next()?;
    matches.next().is_none().then_some(group)
}

fn group_windows(group: &Value) -> Option<Vec<Value>> {
    let mut windows = Vec::new();
    let mut labels = std::collections::HashSet::new();
    for item in group["buckets"].as_array()? {
        let label = bucket_label(group, item);
        let window = google_bucket_window(item, label)?;
        if !labels.insert(label) || window["resets_at"].as_u64().is_none_or(|t| t == 0) {
            return None;
        }
        windows.push(window);
    }
    (labels.contains("7d") && labels.contains("5h")).then_some(windows)
}

pub(super) fn parse_google_payload(out: &mut Value, value: &Value) {
    let groups = &value["command"]["data"]["groups"];
    let mut found = serde_json::Map::new();
    for name in ["Gemini Models", "Claude and GPT models"] {
        if let Some(windows) = named_group(groups, name).and_then(group_windows) {
            found.insert(name.to_owned(), Value::Array(windows));
        }
    }
    if let Some(windows) = found.get("Gemini Models").cloned() {
        out["windows"] = windows;
        out["groups"] = Value::Object(found);
    } else {
        out["windows"] = json!([]);
        out["groups"] = json!({});
        out["error"] = json!("usage unavailable");
    }
}

fn google_failure_message(output: &std::process::Output) -> &'static str {
    let combined = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
    .to_ascii_lowercase();
    if combined.contains("sign in") {
        "login required"
    } else {
        "usage unavailable"
    }
}

pub(super) fn signed_in_email(stdout: &str) -> Option<String> {
    for line in stdout.lines() {
        let line = line.trim_start();
        let Some(rest) = line.strip_prefix("Signed in as ") else {
            continue;
        };
        let Some((email, _)) = rest.split_once(" (Google OAuth)") else {
            continue;
        };
        let email = email.trim();
        if !email.is_empty() && email.len() <= 320 && email.chars().all(|c| !c.is_whitespace() && !c.is_control()) {
            return Some(email.to_owned());
        }
    }
    None
}

fn status_account(bin: &Path, env: &Env) -> Option<String> {
    let mut cmd = Command::new(bin);
    cmd.args(["login", "--status"])
        .current_dir(&env.home)
        .env_clear()
        .env("HOME", &env.home)
        .env("PATH", &env.path_env)
        .env("AGY_CLI_FORCE_FILE_TOKEN_STORAGE", "1")
        .stdin(Stdio::null());
    let output = crate::daemon::output_within(&mut cmd, Duration::from_secs(5)).ok()?;
    if !output.status.success() {
        return None;
    }
    signed_in_email(&String::from_utf8_lossy(&output.stdout))
}

fn legacy_account(env: &Env) -> Option<String> {
    let config = load_json(&env.home.join(".gemini/google_accounts.json"));
    config["active"].as_str().filter(|s| !s.is_empty()).map(str::to_owned)
}

pub(super) fn google(env: &Env) -> Option<Value> {
    let bin = env.executable("agy");
    let status_active = bin.as_deref().and_then(|bin| status_account(bin, env));
    let Some(bin) = bin else {
        let active = legacy_account(env)?;
        let mut out = new_account("google", &active, env.now_ms);
        out["error"] = super::missing_cli("agy");
        return Some(out);
    };
    let Some(active) = status_active else {
        let active = legacy_account(env)?;
        let mut out = new_account("google", &active, env.now_ms);
        out["error"] = json!("usage unavailable");
        return Some(out);
    };
    let mut out = new_account("google", &active, env.now_ms);
    let mut cmd = Command::new(&bin);
    cmd.args(["usage", "--json"])
        .current_dir(&env.home)
        .env_clear()
        .env("HOME", &env.home)
        .env("PATH", &env.path_env)
        .env("AGY_CLI_FORCE_FILE_TOKEN_STORAGE", "1")
        .stdin(Stdio::null());
    let Ok(output) = crate::daemon::output_within(&mut cmd, Duration::from_secs(25)) else {
        out["error"] = json!("usage unavailable");
        return Some(out);
    };
    if !output.status.success() {
        out["error"] = json!(google_failure_message(&output));
        return Some(out);
    }
    match serde_json::from_slice::<Value>(&output.stdout) {
        Ok(v) if v.is_object() => parse_google_payload(&mut out, &v),
        _ => out["error"] = json!("usage unavailable"),
    }
    if status_account(&bin, env).as_deref() != Some(active.as_str()) {
        out["windows"] = json!([]);
        out["groups"] = json!({});
        out["error"] = json!("usage unavailable");
    } else if out["error"].is_null() {
        out["gemini"] = json!(true);
    }
    Some(out)
}
