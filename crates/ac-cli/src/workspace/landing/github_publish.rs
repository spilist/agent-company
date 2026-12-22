//! Exact-report GitHub branch and pull-request publication. The caller serializes each report's
//! publication and retains its reservation across uncertain outcomes.
use super::{Result, bounded_nested, oid};
use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::Command,
};

/// The creation request may have reached GitHub but its reply did not. The marker and the report
/// branch remain the only evidence, so the caller keeps the publication lane and observes again.
#[derive(Debug)]
pub(super) struct PublicationUncertain(pub String);

impl std::fmt::Display for PublicationUncertain {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for PublicationUncertain {}

#[derive(Debug)]
pub(super) struct ClosedUnmerged(u64);

impl std::fmt::Display for ClosedUnmerged {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Integration PR #{} closed without merging", self.0)
    }
}
impl std::error::Error for ClosedUnmerged {}

pub(super) fn repository(repo: &str) -> Result<(&str, &str)> {
    let mut parts = repo.split('/');
    let owner = parts.next().unwrap_or_default();
    let name = parts.next().unwrap_or_default();
    let valid = |s: &str| {
        !s.is_empty()
            && s.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
    };
    if !valid(owner) || !valid(name) || parts.next().is_some() {
        return Err("GitHub repository must be OWNER/REPOSITORY".into());
    }
    Ok((owner, name))
}

fn run(executable: &Path, checkout: &Path, args: &[&str], input: &[u8]) -> Result<Vec<u8>> {
    let mut cmd = Command::new(executable);
    cmd.current_dir(checkout)
        .env("GIT_TERMINAL_PROMPT", "0")
        .args(args);
    bounded_nested(cmd, input, std::time::Duration::from_secs(15))
}

pub fn branch(report: &str) -> Result<String> {
    crate::journal::store::validate_key(report)?;
    Ok(format!(
        "ac-report-{}",
        &crate::storage::digest(report.as_bytes())[..32]
    ))
}

fn marker_path(store: &Path, report: &str) -> Result<PathBuf> {
    Ok(store.join(format!(
        "landing-github-pr-create-{}.json",
        &crate::storage::digest(report.as_bytes())[..32]
    )))
}

pub(super) fn creation_age(store: &Path, report: &str) -> Result<Option<u64>> {
    match fs::metadata(marker_path(store, report)?) {
        Ok(marker) => Ok(Some(
            marker.modified()?.elapsed().map_or(0, |age| age.as_secs()),
        )),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error.into()),
    }
}

fn remote_matches(url: &str, repo: &str) -> bool {
    let url = url.strip_suffix(".git").unwrap_or(url);
    url == format!("https://github.com/{repo}")
        || url == format!("git@github.com:{repo}")
        || url == format!("ssh://git@github.com/{repo}")
}

pub(super) fn verify_remote(git: &Path, checkout: &Path, repo: &str) -> Result<()> {
    for args in [
        &["remote", "get-url", "--all", "origin"][..],
        &["remote", "get-url", "--push", "--all", "origin"][..],
    ] {
        let output = String::from_utf8(run(git, checkout, args, &[])?)?;
        let urls: Vec<_> = output.lines().collect();
        if urls.len() != 1 || !remote_matches(urls[0], repo) {
            return Err(
                "Checkout origin must have exactly one matching GitHub fetch and push URL".into(),
            );
        }
    }
    Ok(())
}

pub(super) fn pull_target(pr: &Value, repo: &str, branch: &str) -> bool {
    pr["head"]["ref"] == branch
        && pr["head"]["sha"].as_str().is_some_and(oid)
        && pr["head"]["repo"]["full_name"] == repo
        && pr["base"]["ref"] == "main"
        && pr["base"]["repo"]["full_name"] == repo
        && pr["number"].as_u64().is_some_and(|n| n > 0)
        && pr["node_id"].as_str().is_some_and(|id| !id.is_empty())
}

fn pull_identity(pr: &Value, repo: &str, branch: &str) -> bool {
    pull_target(pr, repo, branch)
        && (pr["state"] == "open"
            || (pr["state"] == "closed" && pr["merged_at"].as_str().is_some_and(|s| !s.is_empty())))
}

fn pull_valid(pr: &Value, repo: &str, branch: &str, commit: &str) -> bool {
    pull_identity(pr, repo, branch) && pr["head"]["sha"] == commit
}

/// Clear a creation reservation only after observing the exact open or merged PR.
pub fn confirm_observed(
    store: &Path,
    repo: &str,
    report: &str,
    commit: &str,
    pr: &Value,
) -> Result<()> {
    let marker_path = marker_path(store, report)?;
    if !marker_path.exists() {
        return Ok(());
    }
    if !pull_valid(pr, repo, &branch(report)?, commit) {
        return Err("Cannot reconcile a PR creation with a different pull request".into());
    }
    let recorded: Value = serde_json::from_slice(&fs::read(&marker_path)?)?;
    if recorded != json!({"repo": repo, "report": report, "commit": commit}) {
        return Err("PR creation record does not match this report".into());
    }
    fs::remove_file(marker_path)?;
    fs::File::open(store)?.sync_all()?;
    Ok(())
}

/// Read an existing open or merged PR, refusing an ambiguous or closed-unmerged result.
pub fn lookup(
    repo: &str,
    report: &str,
    commit: &str,
    checkout: &Path,
    gh: &Path,
) -> Result<Option<Value>> {
    lookup_impl(repo, report, commit, checkout, gh, false)
}

/// Observe the report PR after update-branch, verifying the reported commit remains an ancestor.
pub fn lookup_updated(
    repo: &str,
    report: &str,
    commit: &str,
    checkout: &Path,
    gh: &Path,
) -> Result<Option<Value>> {
    lookup_impl(repo, report, commit, checkout, gh, true)
}

fn lookup_impl(
    repo: &str,
    report: &str,
    commit: &str,
    checkout: &Path,
    gh: &Path,
    updated: bool,
) -> Result<Option<Value>> {
    let (owner, _) = repository(repo)?;
    if !oid(commit) {
        return Err("Publication requires a full lowercase commit ID".into());
    }
    let branch = branch(report)?;
    let path =
        format!("repos/{repo}/pulls?state=all&head={owner}%3A{branch}&base=main&per_page=100");
    let pulls: Value = serde_json::from_slice(&run(
        gh,
        checkout,
        &["api", "--hostname", "github.com", "--method", "GET", &path],
        &[],
    )?)?;
    let pulls = pulls
        .as_array()
        .ok_or("Invalid GitHub pull request listing")?;
    if pulls.len() >= 100 {
        return Err("Pull request listing is incomplete".into());
    }
    if pulls.len() > 1 {
        return Err(
            "Multiple pull requests use this report branch; reconcile before continuing".into(),
        );
    }
    if let Some(pr) = pulls.first() {
        // A missing merged_at is unknown. GitHub explicitly returns null for an unmerged PR.
        if pr["state"] == "closed"
            && pr.get("merged_at") == Some(&Value::Null)
            && pr.get("merged").is_none_or(|merged| merged == false)
            && pr["head"]["sha"] == commit
            && pull_target(pr, repo, &branch)
        {
            return Err(ClosedUnmerged(pr["number"].as_u64().unwrap()).into());
        }
        if !pull_identity(pr, repo, &branch) {
            return Err("Existing pull request does not match report branch, repository or base, or was closed without merging".into());
        }
        let head = pr["head"]["sha"].as_str().ok_or("PR head missing")?;
        if head != commit {
            if !updated {
                return Err("Existing pull request does not match report head".into());
            }
            let compare = format!("repos/{repo}/compare/{commit}...{head}");
            let value: Value = serde_json::from_slice(&run(
                gh,
                checkout,
                &[
                    "api",
                    "--hostname",
                    "github.com",
                    "--method",
                    "GET",
                    &compare,
                ],
                &[],
            )?)?;
            if value["status"] != "ahead" && value["status"] != "identical" {
                return Err("Report commit is not an ancestor of the PR head".into());
            }
        }
        return Ok(Some(pr.clone()));
    }
    Ok(None)
}

fn push_report(
    repo: &str,
    checkout: &Path,
    git: &Path,
    commit: &str,
    reference: &str,
    before_effect: impl FnOnce() -> Result<()>,
) -> Result<()> {
    if repo.eq_ignore_ascii_case("spilist/agent-company")
        && !crate::docs::public::push(checkout, commit)?
    {
        return Err("Report commit failed public repository admission".into());
    }
    before_effect()?;
    run(
        git,
        checkout,
        &[
            "-c",
            "core.hooksPath=/dev/null",
            "push",
            "--porcelain",
            &format!("--force-with-lease={reference}:"),
            "origin",
            &format!("{commit}:{reference}"),
        ],
        &[],
    )?;
    Ok(())
}

/// Returns a validated PR after observing it. None means an effect was attempted and a later
/// observation must confirm it. A failed or timed-out remote operation has unknown outcome.
pub fn publish(
    repo: &str,
    report: &str,
    commit: &str,
    checkout: &Path,
    gh: &Path,
    git: &Path,
    store: &Path,
) -> Result<Option<Value>> {
    let client = super::github::GitHub {
        repository: repo,
        executable: gh,
    };
    publish_checked(&client, report, commit, checkout, git, store, || Ok(()))
}

pub(super) fn publish_checked(
    client: &super::github::GitHub<'_>,
    report: &str,
    commit: &str,
    checkout: &Path,
    git: &Path,
    store: &Path,
    before_effect: impl FnOnce() -> Result<()>,
) -> Result<Option<Value>> {
    let (repo, gh) = (client.repository, client.executable);
    repository(repo)?;
    if !oid(commit) {
        return Err("Publication requires a full lowercase commit ID".into());
    }
    let checkout = checkout.canonicalize()?;
    let branch = branch(report)?;
    let reference = format!("refs/heads/{branch}");
    let root = String::from_utf8(run(git, &checkout, &["rev-parse", "--show-toplevel"], &[])?)?;
    if Path::new(root.trim()) != checkout {
        return Err("Publication checkout must be a Git root".into());
    }
    verify_remote(git, &checkout, repo)?;
    let marker_path = marker_path(store, report)?;
    let marker = json!({"repo": repo, "report": report, "commit": commit});
    let pending = if marker_path.exists() {
        let recorded: Value = serde_json::from_slice(&fs::read(&marker_path)?)?;
        if recorded != marker {
            return Err("Another PR creation attempt requires reconciliation".into());
        }
        true
    } else {
        false
    };
    if let Some(pr) = lookup(repo, report, commit, &checkout, gh)? {
        confirm_observed(store, repo, report, commit, &pr)?;
        return Ok(Some(pr));
    }
    if pending {
        return Err(PublicationUncertain(
            "PR creation outcome remains unknown; wait for observation or reconcile it".into(),
        )
        .into());
    }
    let object = format!("{commit}^{{commit}}");
    let resolved = String::from_utf8(run(
        git,
        &checkout,
        &["rev-parse", "--verify", &object],
        &[],
    )?)?;
    if resolved.trim() != commit {
        return Err("Report commit is absent or does not resolve to itself".into());
    }
    let listed = String::from_utf8(run(
        git,
        &checkout,
        &["ls-remote", "--heads", "origin", &reference],
        &[],
    )?)?;
    if listed.is_empty() {
        push_report(repo, &checkout, git, commit, &reference, before_effect)?;
        return Ok(None);
    }
    if listed.trim() != format!("{commit}\t{reference}") {
        return Err("Report branch exists at a different commit or listing is ambiguous".into());
    }
    let path = format!("repos/{repo}/pulls");
    let body = serde_json::to_vec(
        &json!({"title":format!("Integrate report {report}"),"head":branch,"base":"main","body":format!("Automated integration of report {report} at {commit}.\n\n{}", include_str!("pr-friction.txt").trim())}),
    )?;
    before_effect()?;
    // Reserve before the external effect. Even an empty/partial marker after a crash fails closed.
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&marker_path)?;
    file.write_all(serde_json::to_string(&marker)?.as_bytes())?;
    file.sync_all()?;
    fs::File::open(store)?.sync_all()?;
    if let Err(error) = run(
        gh,
        &checkout,
        &[
            "api",
            "--hostname",
            "github.com",
            "--method",
            "POST",
            &path,
            "--input",
            "-",
        ],
        &body,
    ) {
        return Err(PublicationUncertain(format!("PR creation outcome unknown: {error}")).into());
    }
    Ok(None)
}

#[cfg(test)]
mod public_test;
#[cfg(test)]
mod tests {
    use super::*;
    use crate::process_support::fixture;

    const COMMIT: &str = "1111111111111111111111111111111111111111";

    fn pull_request() -> Value {
        let branch = branch("report-1").unwrap();
        json!({"number":1,"node_id":"PR_1","state":"open","head":{"ref":branch,"sha":COMMIT,"repo":{"full_name":"owner/repo"}},"base":{"ref":"main","repo":{"full_name":"owner/repo"}}})
    }

    #[test]
    fn unknown_push_and_pr_creation_reobserve_without_duplicate_effects() {
        let dir = tempfile::tempdir().unwrap();
        let checkout = dir.path().canonicalize().unwrap();
        let git = checkout.join("git");
        let gh = checkout.join("gh");
        let pushed = checkout.join("pushed");
        let created = checkout.join("created");
        let visible = checkout.join("visible");
        fs::write(checkout.join("pr"), pull_request().to_string()).unwrap();
        fixture(&git, "unit-git");
        fixture(&gh, "unit-gh");
        let publish_once = || {
            publish(
                "owner/repo",
                "report-1",
                COMMIT,
                &checkout,
                &gh,
                &git,
                &checkout,
            )
        };
        assert!(publish_once().is_err());
        assert!(pushed.exists());
        assert!(publish_once().is_err());
        assert!(created.exists());
        // GitHub may not yet list the PR despite having accepted the request: no second POST.
        assert!(publish_once().is_err());
        assert!(marker_path(&checkout, "report-1").unwrap().exists());
        fs::write(visible, "visible").unwrap();
        let pr = publish_once().unwrap().unwrap();
        assert_eq!(pr["head"]["sha"], COMMIT);
        assert_eq!(fs::read_to_string(pushed).unwrap(), "push\n");
        assert_eq!(fs::read_to_string(created).unwrap(), "POST\n");
        assert!(!marker_path(&checkout, "report-1").unwrap().exists());
    }

    #[test]
    fn only_explicit_closure_of_the_exact_pull_is_terminal() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let gh = root.join("gh");
        fixture(&gh, "unit-gh");
        fs::write(root.join("created"), "").unwrap();
        fs::write(root.join("visible"), "").unwrap();
        let closed = |pr: &Value| {
            fs::write(root.join("pr"), pr.to_string()).unwrap();
            lookup("owner/repo", "report-1", COMMIT, root, &gh)
                .unwrap_err()
                .is::<ClosedUnmerged>()
        };
        let mut pr = pull_request();
        pr["state"] = json!("closed");
        assert!(!closed(&pr));
        pr["merged_at"] = Value::Null;
        assert!(closed(&pr));
        for field in [
            "/head/sha",
            "/head/ref",
            "/head/repo/full_name",
            "/base/ref",
            "/base/repo/full_name",
        ] {
            let mut other = pr.clone();
            *other.pointer_mut(field).unwrap() = json!("2".repeat(40));
            assert!(!closed(&other));
        }
        pr["merged"] = json!(true);
        assert!(!closed(&pr));
    }

    #[test]
    fn matching_pr_requires_exact_head_base_and_repository() {
        let branch = branch("report-1").unwrap();
        let mut pr = pull_request();
        assert!(pull_valid(&pr, "owner/repo", &branch, COMMIT));
        pr["head"]["sha"] = json!("2".repeat(40));
        assert!(!pull_valid(&pr, "owner/repo", &branch, COMMIT));
        pr["head"]["sha"] = json!(COMMIT);
        pr["base"]["repo"]["full_name"] = json!("other/repo");
        assert!(!pull_valid(&pr, "owner/repo", &branch, COMMIT));
        pr["base"]["repo"]["full_name"] = json!("owner/repo");
        pr["state"] = json!("closed");
        assert!(!pull_valid(&pr, "owner/repo", &branch, COMMIT));
        pr["merged_at"] = json!("2026-12-10T00:00:00Z");
        assert!(pull_valid(&pr, "owner/repo", &branch, COMMIT));
        assert!(!remote_matches(
            "https://evil.example/owner/repo.git",
            "owner/repo"
        ));
    }
}
