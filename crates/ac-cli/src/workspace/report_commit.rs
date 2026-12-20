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

#[cfg(test)]
pub(super) fn check(checkout: &Path, actor: &str, task: Option<&str>, commit: &str) -> Result<()> {
    verify(checkout, actor, task, commit, true)
}

fn verify(
    checkout: &Path,
    actor: &str,
    task: Option<&str>,
    commit: &str,
    require_branch: bool,
) -> Result<()> {
    if !super::landing::oid(commit) {
        return Err(
            format!("Report commit {commit} must be a full lowercase Git object ID").into(),
        );
    }
    if rev_parse(checkout, &format!("{commit}^{{commit}}")).is_none() {
        let _ = super::landing::share::ensure_commit(checkout, commit);
    }
    let Some(resolved) = rev_parse(checkout, &format!("{commit}^{{commit}}")) else {
        return Err(format!(
            "Report commit {commit} does not resolve to a commit in this repository"
        )
        .into());
    };
    let branches: Vec<String> = std::iter::once(format!("worker/{actor}"))
        .chain(task.map(|task| format!("worker/{actor}-{task}")))
        .collect();
    let refreshed = crate::workspace::landing::share::fetch_worker_refs(
        checkout,
        std::time::Duration::from_secs(10),
    )
    .is_ok();
    let at = |reference: String| rev_parse(checkout, &reference);
    if branches.iter().any(|branch| {
        (refreshed && at(format!("refs/remotes/origin/{branch}")).as_deref() == Some(&resolved))
            || at(format!("refs/heads/{branch}")).as_deref() == Some(&resolved)
    }) {
        return Ok(());
    }
    if let Some(branch) = branches.iter().find(|branch| {
        at(format!("refs/remotes/origin/{branch}")).is_some()
            || at(format!("refs/heads/{branch}")).is_some()
    }) {
        return Err(
            format!("Report commit {commit} must equal the reported branch {branch} tip").into(),
        );
    }
    if require_branch {
        Err(format!(
            "Report commit {commit} requires an existing {} branch tip",
            branches.join(" or ")
        )
        .into())
    } else {
        Ok(())
    }
}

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
    if cfg!(debug_assertions) && root.join("report-commit-fixture").exists() {
        return Ok(());
    }
    if !super::landing::oid(commit) {
        return Err(
            format!("Report commit {commit} must be a full lowercase Git object ID").into(),
        );
    }
    let task_id = task;
    let task_doc: Option<String> = db
        .query_row("SELECT document FROM tasks WHERE id=?1", [task], |r| {
            r.get(0)
        })
        .optional()?;
    let task_doc = task_doc.ok_or_else(|| format!("Report task {task} cannot be validated"))?;
    let task: Value = serde_json::from_str(&task_doc)?;
    let mission_id = task["mission"]
        .as_str()
        .filter(|id| !id.is_empty())
        .ok_or("Report task has no mission")?;
    let mission_doc: String = db
        .query_row(
            "SELECT document FROM missions WHERE id=?1",
            [mission_id],
            |r| r.get(0),
        )
        .optional()?
        .ok_or_else(|| format!("Report task mission {mission_id} is missing"))?;
    let mission: Value = serde_json::from_str(&mission_doc)?;
    let slug = task["repository"]
        .as_str()
        .filter(|slug| !slug.is_empty())
        .or_else(|| {
            mission["repository"]
                .as_str()
                .filter(|slug| !slug.is_empty())
        })
        .unwrap_or("ac")
        .to_owned();
    let checkout = super::repositories::checkout(&slug).ok_or_else(|| {
        format!("Report repository {slug} has no checkout to validate its commit")
    })?;
    verify(&checkout, actor, Some(task_id), commit, true)?;
    Ok(())
}

#[cfg(test)]
#[path = "report_commit_tests.rs"]
mod tests;
