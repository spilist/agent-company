//! GitHub Verify observations shared by landing and the CI planner.
use super::Result;
use serde_json::Value;

pub(super) fn complete_list<'a>(data: &'a Value, key: &str) -> Result<&'a [Value]> {
    let rows = data[key]
        .as_array()
        .ok_or_else(|| format!("Missing {key}"))?;
    if data["total_count"] != rows.len() {
        return Err(format!("Incomplete {key}").into());
    }
    Ok(rows)
}

pub(super) fn successful_job<'a>(
    data: &'a Value,
    name: &str,
    id: u64,
    head: &str,
    attempt: impl FnOnce(u64) -> bool,
) -> Result<&'a Value> {
    let jobs = complete_list(data, "jobs")?;
    let mut matching = jobs.iter().filter(|job| job["name"] == name);
    let job = matching.next().ok_or("Missing job")?;
    if matching.next().is_some()
        || id == 0
        || job["run_id"] != id
        || !job["run_attempt"]
            .as_u64()
            .filter(|n| *n > 0)
            .is_some_and(attempt)
        || job["head_sha"] != head
        || job["status"] != "completed"
        || job["conclusion"] != "success"
    {
        return Err(
            format!("Verify run {id} lacks a unique successful {name} job for {head}").into(),
        );
    }
    Ok(job)
}

// Count all matching names before judging success, including failed duplicates.
pub(super) fn unique_step<'a>(steps: &'a [Value], prefix: &str) -> Option<&'a str> {
    let mut matches = steps.iter().filter_map(|s| {
        let value = s["name"].as_str()?.strip_prefix(prefix)?;
        Some((
            value,
            s["status"] == "completed" && s["conclusion"] == "success",
        ))
    });
    match (matches.next(), matches.next()) {
        (Some((value, true)), None) => Some(value),
        _ => None,
    }
}

// All objects in the receipt use the head's hash format. A null ID names no object.
fn marker_oid(value: &str, head: &str) -> bool {
    matches!(value.len(), 40 | 64)
        && value.len() == head.len()
        && value
            .bytes()
            .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
        && value.bytes().any(|b| b != b'0')
}

pub(super) fn recorded_pair<'a>(
    steps: &'a [Value],
    number: u64,
    head: &str,
) -> Option<(&'a str, &'a str)> {
    let (base, merge) = unique_step(steps, "Record tree for PR ")?
        .strip_prefix(&format!("#{number} base "))?
        .split_once(" merge ")?;
    (marker_oid(base, head) && marker_oid(merge, head)).then_some((base, merge))
}

pub(super) fn verified_tree<'a>(steps: &'a [Value], head: &str) -> Option<&'a str> {
    unique_step(steps, "Verified tree ").filter(|tree| marker_oid(tree, head))
}
