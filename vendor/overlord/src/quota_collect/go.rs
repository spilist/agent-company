use serde_json::{Value, json};

use super::transport::curl_json;
use super::{Env, load_json, new_account, window};

#[path = "go_store.rs"]
mod go_store;

pub(super) fn go(env: &Env) -> Vec<Value> {
    let pi_go = load_json(&env.pi_home.join("auth.json"));
    let opencode_key = match go_store::profile(&env.home) {
        go_store::Profile::Legacy => load_json(&env.home.join(".local/share/opencode/auth.json"))["opencode-go"]["key"]
            .as_str()
            .map(str::to_owned),
        go_store::Profile::Key(key) => Some(key),
        go_store::Profile::Unsupported | go_store::Profile::Unverified => None,
    };
    let pi = pi_go["opencode-go"]["key"].as_str();
    distinct_accounts(pi, opencode_key.as_deref(), |token| account(env, token))
}

fn distinct_accounts(pi: Option<&str>, opencode: Option<&str>, fetch: impl Fn(&str) -> Value + Sync) -> Vec<Value> {
    let pi = pi.filter(|s| !s.trim().is_empty());
    let opencode = opencode.filter(|s| !s.trim().is_empty() && Some(*s) != pi);
    match (pi, opencode) {
        (Some(a), Some(b)) => std::thread::scope(|scope| {
            let other = scope.spawn(|| fetch(b));
            let mut accounts = vec![fetch(a)];
            accounts.extend(other.join().ok());
            accounts
        }),
        (a, b) => a.or(b).map(fetch).into_iter().collect(),
    }
}

fn account(env: &Env, token: &str) -> Value {
    let mut out = new_account("go", token, env.now_ms);
    let Ok(resp) = curl_json("https://opencode.ai/inference/go/v1/usage", token, &[]) else {
        out["error"] = json!("usage unavailable");
        return out;
    };
    match windows(&resp["usage"]) {
        Some(windows) => out["windows"] = Value::Array(windows),
        None => out["error"] = json!("usage unavailable"),
    }
    out
}

fn windows(usage: &Value) -> Option<Vec<Value>> {
    let mut windows = Vec::new();
    for (key, label) in go_store::GO_METERS {
        let item = usage.get(key)?;
        let percent = item["percent"].as_f64().filter(|p| (0.0..=100.0).contains(p))?;
        let used = match item.get("status").and_then(Value::as_str) {
            Some("rate-limited") => 100.0,
            Some("ok") => percent,
            None if item.get("status").is_none() => percent,
            _ => return None,
        };
        let w = window(label, Some(used), &item["resetsAt"])?;
        if item.get("resetsAt").is_some() && w["resets_at"].as_u64().unwrap_or_default() == 0 {
            return None;
        }
        windows.push(w);
    }
    Some(windows)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[test]
    fn a_good_window_cannot_hide_a_broken_or_exhausted_one() {
        let complete = json!({"rolling":{"percent":5}, "weekly":{"percent":1}, "monthly":{"percent":0}});
        for (key, _) in go_store::GO_METERS {
            let mut partial = complete.clone();
            partial.as_object_mut().unwrap().remove(key);
            assert!(windows(&partial).is_none());
        }
        for bad in [
            json!({"percent": -1}),
            json!({"percent": 101}),
            json!({}),
            json!({"percent": 1, "resetsAt":"?"}),
        ] {
            let mut broken = complete.clone();
            broken["weekly"] = bad;
            assert!(windows(&broken).is_none());
        }
        let readings = windows(&json!({
            "rolling":{"percent":5, "status":"ok"},
            "weekly":{"percent":1},
            "monthly":{"percent":99, "status":"rate-limited", "resetsAt":"2030-09-01T12:00:00Z"}
        }))
        .unwrap();
        assert_eq!(readings[2]["remaining"], 0.0);
    }

    #[test]
    fn each_distinct_go_profile_is_queried_once() {
        let calls = AtomicUsize::new(0);
        let collect = |pi, opencode| {
            calls.store(0, Ordering::Relaxed);
            let accounts = distinct_accounts(pi, opencode, |key| {
                calls.fetch_add(1, Ordering::Relaxed);
                json!(key)
            });
            assert_eq!(calls.load(Ordering::Relaxed), accounts.len());
            Value::Array(accounts)
        };
        let (a, b) = (Some("pi"), Some("opencode"));
        assert_eq!(collect(a, b), json!(["pi", "opencode"]));
        assert_eq!(collect(a, a), json!(["pi"]));
        assert_eq!(collect(a, None), json!(["pi"]));
        assert_eq!(collect(None, b), json!(["opencode"]));
        assert_eq!(collect(Some(" "), b), json!(["opencode"]));
        assert_eq!(collect(None, Some("")), json!([]));
    }
}
