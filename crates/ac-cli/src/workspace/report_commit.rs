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
pub(super) fn check(checkout: &Path, actor: &str, task: &str, commit: &str) -> Result<()> {
    verify(checkout, actor, task, commit, true)
}

/// The branch a worker pushes its handoff to: one per session and task, so members sharing a
/// session name, who always hold different tasks, never share one. Session names and task IDs
/// never contain `@`, so the readable form is unambiguous. A pair whose readable form Git would
/// refuse, whose name would be too long for a file, or that has an uppercase letter (so two
/// names differing only in case never alias as files on a case-insensitive checkout) falls back
/// to a digest of the pair.
pub(crate) fn handoff_branch(actor: &str, task: &str) -> String {
    let name = format!("{actor}@{task}");
    let safe = name.len() <= 200
        && name
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || b"._-@".contains(&c))
        && !name.contains("..")
        && !name.starts_with('.')
        && !name.ends_with('.')
        && !name.ends_with(".lock");
    if safe {
        format!("worker/{name}")
    } else {
        format!(
            "worker/ac-handoff-{}",
            &crate::storage::digest(name.as_bytes())[..24]
        )
    }
}

fn verify(
    checkout: &Path,
    actor: &str,
    task: &str,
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
    let refreshed = crate::workspace::landing::share::fetch_worker_refs(
        checkout,
        std::time::Duration::from_secs(10),
    )
    .is_ok();
    let tips = |branch: &str| {
        [
            rev_parse(checkout, &format!("refs/remotes/origin/{branch}")).filter(|_| refreshed),
            rev_parse(checkout, &format!("refs/heads/{branch}")),
        ]
    };
    let exists = |branch: &str| {
        rev_parse(checkout, &format!("refs/remotes/origin/{branch}")).is_some()
            || rev_parse(checkout, &format!("refs/heads/{branch}")).is_some()
    };
    let task_branch = handoff_branch(actor, task);
    let session_branch = format!("worker/{actor}");
    // Once the task branch exists only it speaks for this task, so a commit another task left
    // at the session-wide branch cannot be reported here.
    let branch = if exists(&task_branch) || !exists(&session_branch) {
        &task_branch
    } else {
        &session_branch
    };
    if tips(branch)
        .iter()
        .any(|tip| tip.as_deref() == Some(&resolved))
    {
        return Ok(());
    }
    if exists(branch) {
        return Err(format!(
            "Report commit {commit} must equal the {branch} tip; push your commit to {task_branch} and never move another member's branch"
        )
        .into());
    }
    if require_branch {
        Err(format!(
            "Report commit {commit} requires an existing {task_branch} branch tip; push it there"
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
    let task_doc: Option<String> = db
        .query_row("SELECT document FROM tasks WHERE id=?1", [task], |r| {
            r.get(0)
        })
        .optional()?;
    let task_doc = task_doc.ok_or_else(|| format!("Report task {task} cannot be validated"))?;
    let task_id = task;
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
    verify(&checkout, actor, task_id, commit, true)?;
    Ok(())
}

#[cfg(test)]
#[path = "report_commit_tests.rs"]
mod tests;
