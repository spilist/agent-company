use super::{Result, bounded_for, oid};
use crate::slots::line;
use std::{path::Path, process::Command, time::Duration};

pub(super) fn clean(repo: &Path) -> Result<()> {
    if line(repo, &["branch", "--show-current"])? != "main"
        || !line(repo, &["status", "--porcelain"])?.is_empty()
    {
        return Err("Queue needs clean primary main".into());
    }
    Ok(())
}

pub(crate) fn fetch_worker_refs(repo: &Path, duration: Duration) -> Result<()> {
    let mut command = Command::new("git");
    command
        .current_dir(repo)
        .env("GIT_TERMINAL_PROMPT", "0")
        .args([
            "fetch",
            "--no-tags",
            "--prune",
            "origin",
            "+refs/heads/worker/*:refs/remotes/origin/worker/*",
        ]);
    bounded_for(command, &[], duration)?;
    Ok(())
}

/// Whether any machine can fetch the commit: a branch that origin keeps holds it.
pub(crate) fn on_origin(repo: &Path, commit: &str) -> Result<bool> {
    fetch_worker_refs(repo, Duration::from_secs(60))?;
    let kept = ["worker", "main", "HEAD"].map(|name| format!("refs/remotes/origin/{name}"));
    let mut refs = vec!["for-each-ref", "--count=1", "--contains", commit];
    refs.extend(kept.iter().map(String::as_str));
    Ok(line(repo, &refs).is_ok_and(|held| !held.is_empty()))
}

fn present(repo: &Path, commit: &str) -> bool {
    Command::new("git")
        .current_dir(repo)
        .args(["cat-file", "-e", &format!("{commit}^{{commit}}")])
        .status()
        .is_ok_and(|status| status.success())
}

pub(crate) fn ensure_commit(repo: &Path, commit: &str) -> Result<()> {
    if commit == "HEAD" {
        return Ok(());
    }
    if !oid(commit) {
        return Err("A shared commit must be a full Git object ID".into());
    }
    if present(repo, commit) {
        return Ok(());
    }
    let fetched = fetch_worker_refs(repo, Duration::from_secs(60));
    if present(repo, commit) {
        return Ok(());
    }
    match fetched {
        Err(error) => Err(format!(
            "Commit {commit} is unavailable here and its worker ref could not be fetched: {error}"
        )
        .into()),
        Ok(_) => Err(format!(
            "Commit {commit} is unavailable here; the reporting worker did not push its worker handoff branch"
        )
        .into()),
    }
}

#[cfg(test)]
#[path = "share_tests.rs"]
mod tests;
