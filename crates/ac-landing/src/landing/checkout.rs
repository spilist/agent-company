use super::{Result, bounded, bounded_for, oid};
use crate::slots::{git::command, line};
use std::{
    env, fs,
    io::Write,
    path::{Path, PathBuf},
    process::Stdio,
    time::Duration,
};

pub(super) const PENDING: &str = ".git/ac-landing-pending";

pub(super) fn reserve(path: &Path, value: impl std::fmt::Display) -> Result<()> {
    let mut file = fs::File::create_new(path)?;
    writeln!(file, "{value}")?;
    file.sync_all()?;
    fs::File::open(path.parent().ok_or("Missing reservation directory")?)?.sync_all()?;
    Ok(())
}

pub(super) fn primary() -> Result<PathBuf> {
    let repo = PathBuf::from(env::var("AC_LANDING_GITHUB_CHECKOUT")?).canonicalize()?;
    if !repo.join(".git").is_dir() {
        return Err("The automatic queue requires the primary checkout".into());
    }
    Ok(repo)
}

pub(super) fn clean(repo: &Path) -> Result<()> {
    if line(repo, &["branch", "--show-current"])? != "main"
        || !line(repo, &["status", "--porcelain"])?.is_empty()
    {
        return Err("Queue needs clean primary main".into());
    }
    Ok(())
}

pub fn fetch_worker_refs(repo: &Path, duration: Duration) -> Result<()> {
    let mut command = command(repo);
    command.env("GIT_TERMINAL_PROMPT", "0").args([
        "fetch",
        "--no-tags",
        "--prune",
        "origin",
        "+refs/heads/worker/*:refs/remotes/origin/worker/*",
    ]);
    bounded_for(command, &[], duration)?;
    Ok(())
}

fn present(repo: &Path, commit: &str) -> bool {
    command(repo)
        .args(["cat-file", "-e", &format!("{commit}^{{commit}}")])
        .status()
        .is_ok_and(|status| status.success())
}

pub fn ensure_commit(repo: &Path, commit: &str) -> Result<()> {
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

pub(super) fn main_ref(repo: &Path) -> Result<String> {
    line(repo, &["rev-parse", "--verify", "refs/remotes/origin/main"])
}

pub(super) fn fetch_ref(repo: &Path, reference: &str) -> Result<()> {
    let mut command = command(repo);
    command
        .env("GIT_TERMINAL_PROMPT", "0")
        .args(["fetch", "--no-tags", "origin", reference]);
    bounded_for(command, &[], Duration::from_secs(60))?;
    Ok(())
}

pub(super) fn fetch(repo: &Path) -> Result<String> {
    fetch_ref(repo, "refs/heads/main:refs/remotes/origin/main")?;
    main_ref(repo)
}

pub fn integrate(repo: &Path, base: &str, commit: &str) -> Result<Option<(String, String)>> {
    if !oid(base) || !oid(commit) || line(repo, &["cat-file", "-t", commit])? != "commit" {
        return Err("Invalid queue input".into());
    }
    let output = command(repo)
        .args(["merge-tree", "--write-tree", base, commit])
        .output()?;
    if output.status.code() == Some(1) {
        return Ok(None);
    }
    let tree = String::from_utf8(output.stdout)?.trim().to_owned();
    if !output.status.success() || !oid(&tree) {
        return Err("Unable to compute integration tree".into());
    }
    let date = line(repo, &["show", "-s", "--format=%cI", commit])?;
    let mut command = command(repo);
    ac_agents::worker_identity(&mut command)
        .env("GIT_AUTHOR_DATE", &date)
        .env("GIT_COMMITTER_DATE", &date);
    command.args([
        "commit-tree",
        &tree,
        "-p",
        base,
        "-p",
        commit,
        "-m",
        "Integrate queued change",
    ]);
    let head = String::from_utf8(bounded(command, &[])?)?.trim().to_owned();
    if !oid(&head)
        || line(repo, &["show", "-s", "--format=%P %T", &head])?
            != format!("{base} {commit} {tree}")
    {
        return Err("Unexpected integration identity".into());
    }
    Ok(Some((head, tree)))
}

pub(super) fn ancestor(repo: &Path, commit: &str, main: &str) -> Option<bool> {
    let status = command(repo)
        .args(["merge-base", "--is-ancestor", commit, main])
        .stderr(Stdio::null())
        .status()
        .ok()?;
    match status.code() {
        Some(0) => Some(true),
        Some(1) => Some(false),
        _ => None,
    }
}

#[cfg(test)]
#[path = "integration_tests.rs"]
mod integration_tests;
#[cfg(test)]
#[path = "checkout_tests.rs"]
mod tests;
