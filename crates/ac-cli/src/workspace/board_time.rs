//! Waiting time in the Decisions page shape (owner: Decisions.svelte).

use serde_json::Value;

/// Elapsed time from `since` to `observed` as Xd Yh / Xh Ym / Xm.
pub(super) fn waited(since: &Value, observed: &Value) -> String {
    let stamps = (
        super::stats::seconds(since.as_str().unwrap_or("")),
        super::stats::seconds(observed.as_str().unwrap_or("")),
    );
    let (Some(at), Some(at_now)) = stamps else {
        return "기록 없음".to_owned();
    };
    let minutes = (at_now - at).max(0) / 60;
    let days = minutes / 1440;
    let hours = (minutes / 60) % 24;
    if days != 0 {
        format!("{days}d {hours}h")
    } else if hours != 0 {
        format!("{}h {}m", hours, minutes % 60)
    } else {
        format!("{minutes}m")
    }
}

pub(super) fn gate_line(view: &Value) -> String {
    let mut p = 0;
    let mut f = 0;
    let mut n = 0;
    let mut a = 0;
    for t in view["journal"]["tasks"].as_array().into_iter().flatten() {
        for r in t["reports"].as_array().into_iter().flatten() {
            match r["gate"]["status"].as_str() {
                Some("pass") => p += 1,
                Some("fail") => f += 1,
                Some("not_run") => n += 1,
                _ => a += 1,
            }
        }
    }
    format!("gate pass {p} fail {f} not_run {n} absent {a} '.journal.tasks[]'")
}
