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

/// The counts line plus the item lines that name its failing and unrun
/// reports. Counts one bucket per task from its newest delivered report:
/// a wait or uncertain row never overwrites a delivered gate, a terminal
/// (accepted or cancelled) task is excluded, and a task with no delivered
/// report is uncounted rather than absent.
pub(super) fn gate_lines(view: &Value) -> (String, Vec<String>) {
    let mut p = 0;
    let mut f = 0;
    let mut n = 0;
    let mut a = 0;
    let mut fails: Vec<String> = Vec::new();
    let mut not_runs: Vec<String> = Vec::new();
    for t in view["journal"]["tasks"].as_array().into_iter().flatten() {
        let phase = t["state"]["phase"].as_str().unwrap_or("");
        if phase == "accepted" || phase == "cancelled" {
            continue;
        }
        let latest = t["reports"]
            .as_array()
            .into_iter()
            .flatten()
            .rev()
            .find(|report| report["outcome"].as_str() == Some("delivered"));
        let Some(report) = latest else {
            continue;
        };
        let id = t["id"].as_str().unwrap_or("기록 없음");
        let report_id = report["id"].as_str().unwrap_or("기록 없음");
        match report["gate"]["status"].as_str() {
            Some("pass") => p += 1,
            Some("fail") => {
                f += 1;
                fails.push(format!("gate_fail {id} {report_id}"));
            }
            Some("not_run") => {
                n += 1;
                not_runs.push(format!("gate_not_run {id} {report_id}"));
            }
            _ => a += 1,
        }
    }
    let mut items = fails;
    items.extend(not_runs);
    (
        format!("gate pass {p} fail {f} not_run {n} absent {a} '.journal.tasks[]'"),
        items,
    )
}

/// Push the counts line and the named gate item lines, capped.
pub(super) fn push_gate_lines(lines: &mut Vec<String>, view: &Value, cap: usize) {
    let (counts, items) = gate_lines(view);
    lines.push(counts);
    let shown = items.len().min(cap);
    lines.extend(items.iter().take(shown).cloned());
    if items.len() > cap {
        lines.push(format!(
            "... {} more '{}'",
            items.len() - cap,
            ".journal.tasks[] | select(((.reports | map(select(.outcome == \"delivered\")) | last) // {} | .gate.status) == \"fail\" or ((.reports | map(select(.outcome == \"delivered\")) | last) // {} | .gate.status) == \"not_run\")"
        ));
    }
}
