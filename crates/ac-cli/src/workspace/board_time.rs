//! Waiting time in the Decisions page shape (owner: Decisions.svelte).

use serde_json::Value;

/// Elapsed time from `since` to `observed` as Xd Yh / Xh Ym / Xm.
pub(super) fn waited(since: &Value, observed: &Value) -> String {
    let stamps = (
        super::task_time::seconds(since.as_str().unwrap_or("")),
        super::task_time::seconds(observed.as_str().unwrap_or("")),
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

/// One bucket per non-terminal task from its newest delivered report.
pub(super) fn push_gate_lines(lines: &mut Vec<String>, open: &[&Value], done: &str, cap: usize) {
    let mut p = 0;
    let mut f = 0;
    let mut n = 0;
    let mut a = 0;
    let mut fails: Vec<String> = Vec::new();
    let mut not_runs: Vec<String> = Vec::new();
    for t in open {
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
                let reason = report["gate"]["observation"].as_str().unwrap_or("");
                let reason: String = reason.chars().take(120).collect();
                fails.push(format!("gate_fail {id} {report_id} · {reason}"));
            }
            Some("not_run") => {
                n += 1;
                not_runs.push(format!("gate_not_run {id} {report_id}"));
            }
            _ => a += 1,
        }
    }
    let query = format!(
        r#".journal.tasks[] | select({done} | not) | .id as $task | last(.reports[]? | select(.outcome == "delivered")) | select(.) | {{task:$task, report:.id, gate:(.gate.status // "absent")}}"#
    );
    lines.push(format!(
        "gate pass {p} fail {f} not_run {n} absent {a} '{query}'"
    ));
    let total = fails.len() + not_runs.len();
    lines.extend(fails.into_iter().chain(not_runs).take(cap));
    if total > cap {
        lines.push(format!(
            r#"... {} more '{query} | select(.gate == "fail" or .gate == "not_run")'"#,
            total - cap
        ));
    }
}
