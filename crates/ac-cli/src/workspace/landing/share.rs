//! Workers on any machine share their commit on a `worker/NAME` ref so a later worker or the
//! queue can continue it without manual copying.
use super::{Result, bounded_for, oid};
use std::{path::Path, process::Command, time::Duration};

fn present(repo: &Path, commit: &str) -> bool {
    Command::new("git")
        .current_dir(repo)
        .args(["cat-file", "-e", &format!("{commit}^{{commit}}")])
        .status()
        .is_ok_and(|status| status.success())
}

/// Make COMMIT readable in REPO, fetching shared worker refs from origin when it is missing.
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
    let mut command = Command::new("git");
    command
        .current_dir(repo)
        .env("GIT_TERMINAL_PROMPT", "0")
        .args([
            "fetch",
            "--no-tags",
            "origin",
            "+refs/heads/worker/*:refs/remotes/origin/worker/*",
        ]);
    let fetched = bounded_for(command, &[], Duration::from_secs(60));
    if present(repo, commit) {
        return Ok(());
    }
    match fetched {
        Err(error) => Err(format!(
            "Commit {commit} is unavailable here and its worker ref could not be fetched: {error}"
        )
        .into()),
        Ok(_) => Err(format!(
            "Commit {commit} is unavailable here; the reporting worker did not push its worker/NAME handoff ref"
        )
        .into()),
    }
}

#[cfg(test)]
#[path = "share_tests.rs"]
mod tests;
