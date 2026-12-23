use serde_json::Value;
use std::collections::BTreeMap;
use std::path::PathBuf;

#[cfg(test)]
#[path = "seat_policy_tests.rs"]
mod tests;

fn attempt_basis_parts<'a>(latest: Option<&'a str>, rejected: Option<&'a str>) -> &'a str {
    latest.or(rejected).unwrap_or_default()
}

pub(in crate::workspace::worker) fn attempt_basis(task: &Value) -> &str {
    let rejected = task["assessments"]
        .as_array()
        .and_then(|a| a.last())
        .filter(|a| a["verdict"] == "reject")
        .and_then(|a| a["report"].as_str());
    attempt_basis_parts(task["latest_report"].as_str(), rejected)
}

pub(crate) fn attempt_basis_task(task: &crate::journal::types::Task) -> &str {
    let rejected = task
        .assessments
        .last()
        .filter(|a| a.verdict == crate::journal::types::Verdict::Reject)
        .map(|a| a.report.as_str());
    attempt_basis_parts(task.latest_report.as_deref(), rejected)
}

pub(crate) fn report_commit(task: &Value) -> Option<&str> {
    let latest = task["latest_report"].as_str()?;
    task["reports"]
        .as_array()?
        .iter()
        .find(|report| report["id"].as_str() == Some(latest))
        .and_then(|report| report["commit"].as_str())
}

pub(crate) fn admissible(view: &Value, task: &Value) -> bool {
    let Some(commit) = report_commit(task) else {
        return true;
    };
    let Ok(slug) = super::repository(view, &serde_json::json!(task["id"])) else {
        return false;
    };
    let Some(checkout) = crate::workspace::repositories::checkout(&slug) else {
        return false;
    };
    crate::workspace::landing::share::ensure_commit(&checkout, commit).is_ok()
}

pub(crate) fn peer_repository_ready(row: &Value, mapped: &BTreeMap<String, PathBuf>) -> bool {
    let Some(path) = row["repository"].as_str().and_then(|slug| mapped.get(slug)) else {
        return false;
    };
    if !path.is_dir() {
        return false;
    }
    match row["commit"].as_str() {
        None | Some("") | Some("HEAD") => true,
        Some(commit) => crate::workspace::landing::share::ensure_commit(path, commit).is_ok(),
    }
}

pub(crate) fn retain_local(view: &Value, list: &mut Vec<String>) {
    list.retain(|id| {
        view["journal"]["tasks"]
            .as_array()
            .and_then(|tasks| tasks.iter().find(|task| task["id"].as_str() == Some(id)))
            .is_some_and(|task| admissible(view, task))
    });
}
