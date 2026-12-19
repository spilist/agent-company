//! One server-side token total per role and for the readable local logs, with completeness
//! separated from numeric value so an unreadable source or missing field is a lower bound or
//! unknown, never a zero.
use super::{Value, json};
use std::collections::BTreeMap;

fn group_complete(group: &Value) -> bool {
    !group["partial"].as_bool().unwrap_or(true)
        && group["noncached"].is_i64()
        && group["output"].is_i64()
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

/// Subagent totals by the root role, from the same complete/known rule as role totals.
pub(super) fn owners(groups: &[Value], coverage: &Value, refresh_blocked: bool) -> Vec<Value> {
    let source_complete = coverage_complete(coverage, refresh_blocked);
    let mut by_owner: BTreeMap<String, Vec<Value>> = BTreeMap::new();
    for group in groups.iter().filter(|group| group["role"] == "subagent") {
        by_owner
            .entry(group["owner"].as_str().unwrap_or("unknown").to_owned())
            .or_default()
            .push(group.clone());
    }
    by_owner
        .into_iter()
        .map(|(owner, rows)| {
            let total = total(&rows, source_complete);
            json!({"owner": owner, "value": total["value"], "complete": total["complete"]})
        })
        .collect()
}
