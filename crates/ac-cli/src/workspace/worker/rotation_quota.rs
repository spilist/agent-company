use super::{Quota, Value};
use ac_agents::account::GO_METERS;

pub(in crate::workspace::worker) fn windows_positive(windows: &Value, now: u64) -> Option<bool> {
    let rows = windows.as_array().filter(|rows| !rows.is_empty())?;
    let mut positive = true;
    for window in rows {
        let reset = window["resets_at"].as_u64().filter(|t| *t != 0)?;
        if reset.checked_mul(1000)? <= now {
            return None;
        }
        let remaining = window["remaining"]
            .as_f64()
            .filter(|n| (0.0..=100.0).contains(n))?;
        positive &= remaining > 0.0;
    }
    Some(positive)
}

fn read_windows(account: &Value, windows: &[Value], now: u64) -> Option<Quota> {
    if !account["error"].is_null() || windows.is_empty() {
        return None;
    }
    let mut positive = true;
    let mut reset_at = None;
    for window in windows {
        if let Some(reset) = window.get("resets_at").filter(|r| !r.is_null()) {
            let seconds = reset.as_u64()?;
            if seconds != 0 {
                let at = seconds.checked_mul(1000)?;
                reset_at = Some(reset_at.map_or(at, |old: u64| old.min(at)));
            }
        }
        let remaining = window["remaining"]
            .as_f64()
            .filter(|n| (0.0..=100.0).contains(n))?;
        positive &= remaining > 0.0;
    }
    let q = Quota {
        positive,
        updated_at: account["updated_at"].as_u64()?,
        reset_at,
    };
    q.fresh(now).then_some(q)
}

fn labelled(windows: &[Value], required: &[&str], provider: Option<&str>) -> bool {
    required.iter().all(|label| {
        let mut same = windows.iter().filter(|w| w["label"] == *label);
        let Some(first) = same.next() else {
            return false;
        };
        same.next().is_none()
            && (provider == Some("go") || first["resets_at"].as_u64().is_some_and(|t| t != 0))
    })
}

pub(in crate::workspace::worker) fn observed(account: &Value, now: u64) -> Option<Quota> {
    if !account["error"].is_null() {
        return None;
    }
    let windows = account["windows"].as_array().filter(|w| !w.is_empty())?;
    let provider = account["provider"].as_str();
    let required: &[&str] = match provider {
        Some("google") if account["gemini"] == true => &["7d", "5h"],
        Some("muse") if windows.len() == 2 => &["window", "weekly"],
        Some("go") if windows.len() == GO_METERS.len() => &GO_METERS.map(|(_, label)| label),
        Some("google" | "muse" | "go") => return None,
        _ => &[],
    };
    labelled(windows, required, provider)
        .then(|| read_windows(account, windows, now))
        .flatten()
}

pub(in crate::workspace::worker) fn observed_group(
    account: &Value,
    group: &str,
    now: u64,
) -> Option<Quota> {
    if account["gemini"] != true {
        return None;
    }
    let windows = account["groups"][group].as_array()?;
    labelled(windows, &["7d", "5h"], Some("google"))
        .then(|| read_windows(account, windows, now))
        .flatten()
}

pub(in crate::workspace::worker) fn observed_model(
    account: &Value,
    model: &str,
    now: u64,
) -> Option<Quota> {
    let windows = account["model_windows"][model].as_array()?;
    labelled(windows, &[], account["provider"].as_str())
        .then(|| read_windows(account, windows, now))
        .flatten()
}
