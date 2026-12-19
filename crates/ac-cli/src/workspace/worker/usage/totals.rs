//! One server-side token total per role and for the readable local logs, with completeness
//! separated from numeric value so an unreadable source or missing field is a lower bound or
//! unknown, never a zero.
use super::{Value, json};

fn group_complete(group: &Value) -> bool {
    group["noncached"].is_i64() && group["output"].is_i64()
}

fn coverage_complete(coverage: &Value, refresh_blocked: bool) -> bool {
    if refresh_blocked {
        return false;
    }
    let Some(map) = coverage.as_object() else {
        return false;
    };
    !map.is_empty()
        && map.values().all(|entry| {
            let Some(row) = entry.as_array().filter(|row| row.len() == 3) else {
                return false;
            };
            let all = row[0].as_u64().unwrap_or_default();
            let missing = row[1].as_u64().unwrap_or(u64::MAX);
            let partial = row[2].as_u64().unwrap_or(u64::MAX);
            all > 0 && missing == 0 && partial == 0
        })
}

fn total(groups: &[Value], complete: bool) -> Value {
    let mut known = 0u64;
    let mut any = false;
    for group in groups {
        if let Some(value) = group["noncached"].as_u64() {
            known += value;
            any = true;
        }
        if let Some(value) = group["output"].as_u64() {
            known += value;
            any = true;
        }
    }
    let value = if any {
        Some(known)
    } else if groups.is_empty() {
        complete.then_some(0)
    } else {
        None
    };
    json!({"value": value, "complete": complete && groups.iter().all(group_complete)})
}

pub(super) fn summarize(
    groups: &[Value],
    coverage: &Value,
    refresh_blocked: bool,
) -> (Value, Vec<Value>) {
    let source_complete = coverage_complete(coverage, refresh_blocked);
    let overall = total(groups, source_complete);
    let mut roles = Vec::new();
    for role in ["main", "worker", "subagent", "unknown"] {
        let rows: Vec<Value> = groups
            .iter()
            .filter(|group| group["role"] == role)
            .cloned()
            .collect();
        let role_total = total(&rows, source_complete);
        roles.push(
            json!({"role": role, "value": role_total["value"], "complete": role_total["complete"]}),
        );
    }
    (overall, roles)
}
