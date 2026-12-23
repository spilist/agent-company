use serde_json::Value;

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
