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
