use super::Result;
use crate::journal::store::load;
use rusqlite::Connection;
use serde_json::Value;
use std::{
    path::{Path, PathBuf},
    process::Command,
};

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
    let found = load(db, "SELECT document FROM tasks WHERE id=?1", task)
        .map_err(|error| format!("Report task {task} cannot be validated: {error}"))?;
    verify(&checkout(db, &found)?, actor, task, commit, true)?;
    Ok(())
}

fn checkout(db: &Connection, task: &Value) -> Result<PathBuf> {
    let slug = super::landing::supervisor::task_repository(db, task)?;
    super::repositories::checkout(&slug).ok_or_else(|| {
        format!("Report repository {slug} has no checkout to validate its commit").into()
    })
}

pub(crate) fn continue_from(commit: &str) -> String {
    format!("Continue from {commit}: git fetch, then check it out before working.")
}

/// What main reads when a report leaves out the saved commit its task was to continue from.
pub(super) fn left_out(db: &Connection, task: &str, commit: Option<&str>) -> Result<String> {
    let task: Value = load(db, "SELECT document FROM tasks WHERE id=?1", task)?;
    let Some(saved) = task["continues"].as_str() else {
        return Ok(String::new());
    };
    let within = |commit| {
        let contains = ["merge-base", "--is-ancestor", saved, commit];
        checkout(db, &task).is_ok_and(|at| crate::slots::line(&at, &contains).is_ok())
    };
    Ok(match commit.is_some_and(within) {
        true => String::new(),
        false => format!("\n\nThis report does not include saved commit {saved}."),
    })
}

#[cfg(test)]
#[path = "report_commit_tests.rs"]
mod tests;
