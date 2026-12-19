//! A report commit must resolve to the reporting worker's branch tip when that branch exists.
use super::Result;
use rusqlite::{Connection, OptionalExtension};
use serde_json::Value;
use std::{path::Path, process::Command};

fn rev_parse(checkout: &Path, reference: &str) -> Option<String> {
    let output = Command::new("git")
        .current_dir(checkout)
        .args(["rev-parse", "--verify", "--quiet", reference])
        .output()
        .ok()?;
    let value = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    (output.status.success() && !value.is_empty()).then_some(value)
}

/// Resolve COMMIT in the checkout (fetching worker refs if needed) and compare it with any
/// local or origin-owned `worker/<actor>` tip.
pub(super) fn check(checkout: &Path, actor: &str, commit: &str) -> Result<()> {
    if rev_parse(checkout, &format!("{commit}^{{commit}}")).is_none() {
        let _ = super::landing::share::ensure_commit(checkout, commit);
    }
    let Some(resolved) = rev_parse(checkout, &format!("{commit}^{{commit}}")) else {
        return Err(format!(
            "Report commit {commit} does not resolve to a commit in this repository"
        )
        .into());
    };
    let branch = format!("worker/{actor}");
    for reference in [
        format!("refs/heads/{branch}"),
        format!("refs/remotes/origin/{branch}"),
    ] {
        if let Some(tip) = rev_parse(checkout, &reference) {
            if tip != resolved {
                return Err(format!(
                    "Report commit {commit} must equal the reported branch {branch} tip {tip}"
                )
                .into());
            }
            return Ok(());
        }
    }
    Ok(())
}

/// Resolve the task's repository checkout and validate its reported commit and branch tip.
pub(super) fn validate(
    root: &Path,
    db: &Connection,
    actor: &str,
    task: &str,
    commit: Option<&str>,
) -> Result<()> {
    let Some(commit) = commit else {
        return Ok(());
    };
    // Workspace command fixtures explicitly opt out because they use synthetic commits.
    if root.join("report-commit-fixture").exists() {
        return Ok(());
    }
    let task_doc: Option<String> = db
        .query_row("SELECT document FROM tasks WHERE id=?1", [task], |r| {
            r.get(0)
        })
        .optional()?;
    let Some(task_doc) = task_doc else {
        return Ok(());
    };
    let task: Value = serde_json::from_str(&task_doc)?;
    let mission_id = task["mission"].as_str().unwrap_or_default();
    let mission_doc: Option<String> = db
        .query_row(
            "SELECT document FROM missions WHERE id=?1",
            [mission_id],
            |r| r.get(0),
        )
        .optional()?;
    let mission_repo = mission_doc
        .as_deref()
        .and_then(|s| serde_json::from_str::<Value>(s).ok())
        .and_then(|m| m["repository"].as_str().map(str::to_owned));
    let slug = task["repository"]
        .as_str()
        .map(str::to_owned)
        .or(mission_repo)
        .unwrap_or_else(|| "ac".to_owned());
    if let Some(checkout) = super::repositories::checkout(&slug) {
        check(&checkout, actor, commit)?;
    }
    Ok(())
}

#[cfg(test)]
#[path = "report_commit_tests.rs"]
mod tests;
