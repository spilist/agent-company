use super::generated;
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::PathBuf;

const VISIBLE_WORDS: &[&str] = &[
    "web",
    "svelte",
    "ui",
    "page",
    "board",
    "screen",
    "playwright",
    "css",
    "html",
];

fn visible_result(text: &str) -> bool {
    text.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|token| !token.is_empty())
        .any(|token| {
            VISIBLE_WORDS.contains(&token)
                || ["화면", "웹", "보드", "페이지", "스크린"]
                    .iter()
                    .any(|word| token.contains(word))
        })
}

fn priority(task: &Value) -> u64 {
    let revision = task["revisions"]
        .as_array()
        .and_then(|all| all.last())
        .unwrap_or(task);
    let text = format!(
        "{} {}",
        revision["title"].as_str().unwrap_or(""),
        revision["requirements"].as_str().unwrap_or("")
    );
    generated::task_priority(visible_result(&text))
}

pub(super) fn sort_tasks(out: &mut [String], tasks: &[Value]) {
    out.sort_by(|a, b| {
        let find = |id: &str| {
            tasks
                .iter()
                .find(|task| task["id"].as_str() == Some(id))
                .map(priority)
                .unwrap_or(1)
        };
        let (pa, pb) = (find(a), find(b));
        if generated::priority_before(pa, pb) {
            std::cmp::Ordering::Less
        } else if generated::priority_before(pb, pa) {
            std::cmp::Ordering::Greater
        } else {
            a.cmp(b)
        }
    });
}

#[cfg(test)]
#[path = "seat_policy_tests.rs"]
mod tests;

fn task_text(task: &Value) -> String {
    let revision = task["revisions"]
        .as_array()
        .and_then(|all| all.last())
        .unwrap_or(task);
    format!(
        "{} {}",
        revision["title"].as_str().unwrap_or(""),
        revision["requirements"].as_str().unwrap_or("")
    )
    .to_lowercase()
}

pub(crate) fn requires_linux(task: &Value) -> bool {
    let text = task_text(task).replace("non-linux", " ");
    [
        "linux",
        "linux gate",
        "linux-only",
        "linux only",
        "리눅스",
        "bubblewrap",
        "strace",
        "tla+",
        "native observer",
        "rust process test",
        "isolated rust test",
        "full local verification",
        "cargo xtask rust-test",
    ]
    .iter()
    .any(|marker| text.contains(marker))
}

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
    if !generated::platform_admits(requires_linux(task), std::env::consts::OS == "linux", true) {
        return false;
    }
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
