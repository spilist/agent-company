use super::{Result, command, env, fs, generated::*, git, output, run};
use serde_json::{Value, json};
use std::{collections::BTreeMap, io::Write, path::Path, process::Stdio};

#[path = "../../crates/ac-cli/src/workspace/landing/verify_job.rs"]
mod verify_job;
use verify_job::{complete_list, recorded_pair, successful_job, unique_step, verified_tree};

#[path = "meta_command.rs"]
mod meta_command;
use meta_command::MetaCommand;

pub(super) fn meta(args: &[&str]) -> Option<Result> {
    let [target] = args else { return None };
    Some(match MetaCommand::parse(target)? {
        MetaCommand::Plan => plan(),
        MetaCommand::Test => cases().and_then(|()| super::verify::cases()),
        MetaCommand::Aggregate => aggregate(),
        MetaCommand::Record => record(),
        MetaCommand::SeedRequest => seed_request(),
    })
}

fn api(path: &str) -> Result<Value> {
    let repo = env::var("GITHUB_REPOSITORY")?;
    Ok(serde_json::from_str(&output(
        command("gh").args(["api", &format!("repos/{repo}/{path}")]),
    )?)?)
}

fn oid(text: &str) -> bool {
    text.len() == 40
        && text.bytes().all(|b| b.is_ascii_hexdigit())
        && text.bytes().any(|b| b != b'0')
}

fn latest_verify<'a>(
    data: &'a Value,
    sha: &str,
    number: u64,
    current: u64,
) -> Result<(u64, &'a Value)> {
    let mut runs = BTreeMap::new();
    for run in complete_list(data, "workflow_runs")? {
        let id = run["id"]
            .as_u64()
            .filter(|n| *n > 0)
            .ok_or("Invalid run ID")?;
        if run["name"] != "Verify" || run["event"] != "pull_request" || run["head_sha"] != sha {
            return Err("Unexpected Verify run".into());
        }
        if id == current {
            continue;
        }
        if runs.insert(id, run).is_some() {
            return Err("Duplicate Verify run".into());
        }
    }
    // Merged runs can lose their PR links. Only skip a run known to belong
    // to other PRs. An unassigned success still needs both stamps.
    runs.into_iter()
        .rfind(|(_, run)| {
            run["pull_requests"].as_array().is_none_or(|links| {
                links.is_empty()
                    || links
                        .iter()
                        .any(|p| p["number"].as_u64().is_none_or(|n| n == 0 || n == number))
            })
        })
        .ok_or_else(|| "Missing Verify run".into())
}

fn proof(head: &str, base: &str, tree: &str, get: impl Fn(&str) -> Result<Value>) -> Result<bool> {
    if !oid(head) || !oid(base) || !oid(tree) {
        return Ok(false);
    }
    let pulls = get("pulls?state=closed&sort=updated&direction=desc&per_page=30")?;
    let pr = pulls
        .as_array()
        .ok_or("No pull requests")?
        .iter()
        .find(|p| {
            p["merge_commit_sha"] == head
                && p["merged_at"].is_string()
                && p["base"]["ref"] == "main"
        })
        .ok_or("No merged pull request")?;
    let number = pr["number"].as_u64().ok_or("Missing PR number")?;
    let sha = pr["head"]["sha"]
        .as_str()
        .filter(|s| oid(s))
        .ok_or("Missing PR head")?;
    let runs = get(&format!(
        "actions/workflows/verify.yml/runs?head_sha={sha}&event=pull_request&per_page=100"
    ))?;
    let (id, latest) = latest_verify(&runs, sha, number, 0)?;
    let green = latest["status"] == "completed" && latest["conclusion"] == "success";
    if !green {
        return Ok(false);
    }
    let attempt = latest["run_attempt"]
        .as_u64()
        .filter(|n| *n > 0)
        .ok_or("Invalid Verify attempt")?;
    let jobs = get(&format!("actions/runs/{id}/jobs?per_page=100"))?;
    let steps = successful_steps(&jobs, "verify", id, attempt, sha)?;
    let same = verified_tree(steps, sha) == Some(tree)
        && recorded_pair(steps, number, sha).is_some_and(|(tested_base, _)| tested_base == base);
    Ok(ci_reusable(green, same))
}

/// Run id and base `B_old` of the latest earlier green Verify run for the same
/// PR head. The current run is excluded. The run needs both receipt steps, so a
/// draft run ("Verified tree none") never qualifies.
fn prior_base(
    head: &str,
    number: u64,
    current: u64,
    get: &impl Fn(&str) -> Result<Value>,
) -> Result<(u64, String)> {
    let runs = get(&format!(
        "actions/workflows/verify.yml/runs?head_sha={head}&event=pull_request&per_page=100"
    ))?;
    let (id, latest) = latest_verify(&runs, head, number, current)?;
    if latest["status"] != "completed" || latest["conclusion"] != "success" {
        return Err("Latest earlier run is not green".into());
    }
    let attempt = latest["run_attempt"]
        .as_u64()
        .filter(|n| *n > 0)
        .ok_or("Invalid Verify attempt")?;
    let jobs = get(&format!("actions/runs/{id}/jobs?per_page=100"))?;
    let steps = successful_steps(&jobs, "verify", id, attempt, head)?;
    verified_tree(steps, head).ok_or("Earlier run verified no tree")?;
    let (base, _) = recorded_pair(steps, number, head).ok_or("Earlier run has no receipt")?;
    Ok((id, base.to_owned()))
}

fn git_ok(dir: &Path, args: &[&str]) -> bool {
    command("git")
        .current_dir(dir)
        .args(args)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

/// A base-only move keeps an earlier pass for the same head when every file
/// main changed since is review prose (the one path class the suites never
/// read), still exists and is not changed by the pull request. `checkout` is
/// the merge of `new` and the head. Fail-closed: any unknown is `false`.
fn base_move_reusable(dir: &Path, old: &str, new: &str, checkout: &str) -> bool {
    if !oid(old) || !oid(new) || !oid(checkout) {
        return false;
    }
    if old == new {
        return true;
    }
    if !git_ok(dir, &["merge-base", "--is-ancestor", old, new]) {
        return false;
    }
    let (Ok(moved), Ok(own)) = (changed(dir, old, new), changed(dir, new, checkout)) else {
        return false;
    };
    !moved.is_empty()
        && review_prose_only(&moved)
        && moved
            .iter()
            .all(|p| !own.contains(p) && git_ok(dir, &["cat-file", "-e", &format!("{new}:{p}")]))
}

/// The reason line printed and summarised when suites are reused.
fn reuse(
    dir: &Path,
    (head, base, checkout): (&str, &str, &str),
    (number, current): (u64, u64),
    get: &impl Fn(&str) -> Result<Value>,
) -> Option<String> {
    let (run, old) = prior_base(head, number, current, get)
        .inspect_err(|e| eprintln!("No reusable pass ({e}). Running full CI."))
        .ok()?;
    // The plan checkout is shallow; the old base and its history are needed
    // for the ancestor and diff checks. Trees suffice, so skip blobs.
    if old != base
        && !git_ok(dir, &["cat-file", "-e", &format!("{old}^{{commit}}")])
        && !git_ok(
            dir,
            &[
                "fetch",
                "-q",
                "--no-tags",
                "--filter=blob:none",
                "--depth=2147483647",
                "origin",
                &old,
            ],
        )
    {
        eprintln!("Cannot fetch the earlier base {old}. Running full CI.");
        return None;
    }
    base_move_reusable(dir, &old, base, checkout).then(|| {
        format!(
            "Reusing the passing run {run} of head {head}: base moved {old} -> {base} by review prose only"
        )
    })
}

fn successful_steps<'a>(
    data: &'a Value,
    name: &str,
    id: u64,
    attempt: u64,
    head: &str,
) -> Result<&'a [Value]> {
    let job = successful_job(data, name, id, head, |a| a == attempt)?;
    Ok(job["steps"].as_array().ok_or("Missing steps")?)
}

fn requested(data: &Value, id: u64, head: &str) -> Result<bool> {
    let steps = successful_steps(data, "plan", id, 1, head)?;
    Ok(unique_step(steps, "Scope self-test") == Some(" (seed Lean)"))
}

pub fn seed_request() -> Result {
    let id: u64 = env::var("VERIFY_RUN_ID")?.parse()?;
    let data = api(&format!("actions/runs/{id}/attempts/1/jobs?per_page=100"))?;
    let seed = requested(&data, id, &git(&["rev-parse", "HEAD"])?)?;
    let mut file = fs::OpenOptions::new()
        .append(true)
        .open(env::var("GITHUB_OUTPUT")?)?;
    writeln!(file, "seed={seed}")?;
    Ok(())
}

fn changed(dir: &Path, base: &str, head: &str) -> Result<Vec<String>> {
    if !oid(base) || !oid(head) {
        return Err("Invalid revision".into());
    }
    let paths = output(command("git").current_dir(dir).args([
        "diff",
        "--name-only",
        "-z",
        "--no-renames",
        base,
        head,
        "--",
    ]))?;
    Ok(paths.split_terminator('\0').map(String::from).collect())
}

fn review_prose_only(paths: &[String]) -> bool {
    paths.iter().all(|path| {
        let path = Path::new(path);
        path.starts_with("docs/design/reviews") && path.extension().is_some_and(|ext| ext == "md")
    })
}

fn lean(path: &str) -> bool {
    path == "lean-toolchain"
        || (path.starts_with("crates/ac-cli/")
            && path.contains("/spec/")
            && (path.ends_with(".lean")
                || path.ends_with("/lakefile.toml")
                || path.ends_with("/lake-manifest.json")))
}

fn require_pull_snapshot(dir: &Path, base: &str, head: &str, merge: &str) -> Result {
    if !oid(base) || !oid(head) || !oid(merge) {
        return Err("Missing or invalid pull request merge identity".into());
    }
    let commit = output(
        command("git")
            .current_dir(dir)
            .args(["cat-file", "commit", merge]),
    )?;
    if commit
        .lines()
        .take_while(|line| !line.is_empty())
        .filter_map(|line| line.strip_prefix("parent "))
        .eq([base, head])
    {
        Ok(())
    } else {
        Err(
            "Checked-out merge parents differ from the pull request; verify a fresh merge snapshot"
                .into(),
        )
    }
}

fn classify(
    dir: &Path,
    event: &str,
    draft: bool,
    base: &str,
    head: &str,
    checkout: &str,
    verified: bool,
) -> Result<Value> {
    let pull = event == "pull_request";
    let skip = ci_skip(event == "push", verified);
    let run = ci_run(pull && draft, skip);
    let paths = if ci_inspect(pull, run, skip) {
        if pull {
            require_pull_snapshot(dir, base, head, checkout)?;
            changed(dir, base, checkout).ok()
        } else if oid(base) && oid(head) {
            output(command("git").current_dir(dir).args([
                "merge-base",
                "--is-ancestor",
                base,
                head,
            ]))
            .ok()
            .and_then(|_| changed(dir, base, head).ok())
        } else {
            None
        }
    } else {
        None
    };
    let files = paths.as_deref().unwrap_or_default();
    let docs = docs_only(
        pull,
        run,
        paths.is_some(),
        !files.is_empty(),
        run && review_prose_only(files),
    );
    let seed = ci_seed(skip, paths.is_none() || files.iter().any(|p| lean(p)));
    Ok(json!({"profile":if docs {"docs-only"} else {"full"}, "run":run, "skip":skip, "seed":seed}))
}

/// A running plan with reusable evidence keeps the documentation job only.
fn apply_reuse(result: &mut Value) -> bool {
    let run = result["run"] == true && result["skip"] == false;
    if run {
        result["profile"] = json!("docs-only");
    }
    run
}

pub fn plan() -> Result {
    let get = |key| env::var(key).unwrap_or_default();
    let event = get("CI_EVENT");
    let head = get("CI_HEAD_SHA");
    let checkout = git(&["rev-parse", "HEAD"])?;
    let tree = git(&["rev-parse", "--verify", "HEAD^{tree}"])?;
    let verified = if event == "push" && checkout == head {
        proof(&head, &get("CI_BASE_SHA"), &tree, api).unwrap_or_else(|e| {
            eprintln!("No matching verification ({e}). Running full CI.");
            false
        })
    } else {
        false
    };
    let draft = get("CI_DRAFT") == "true";
    let reason = (event == "pull_request" && !draft)
        .then(|| {
            let number = get("CI_PR_NUMBER").parse().ok()?;
            let current = get("GITHUB_RUN_ID").parse().ok()?;
            let ids = (head.as_str(), get("CI_BASE_SHA"), checkout.as_str());
            reuse(
                Path::new("."),
                (ids.0, &ids.1, ids.2),
                (number, current),
                &api,
            )
        })
        .flatten();
    let mut result = classify(
        Path::new("."),
        &event,
        get("CI_DRAFT") == "true",
        &get("CI_BASE_SHA"),
        &head,
        &checkout,
        verified,
    )?;
    if let Some(reason) = reason.as_deref().filter(|_| apply_reuse(&mut result)) {
        println!("{reason}");
        if let Some(path) = env::var_os("GITHUB_STEP_SUMMARY") {
            let mut file = fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(path)?;
            writeln!(file, "{reason}")?;
        }
    }
    result["tree"] = json!(tree);
    println!("{result}");
    if let Some(path) = env::var_os("GITHUB_OUTPUT") {
        let mut file = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)?;
        for (k, v) in result.as_object().unwrap() {
            writeln!(
                file,
                "{k}={}",
                v.as_str()
                    .map(String::from)
                    .unwrap_or_else(|| v.to_string())
            )?;
        }
    }
    Ok(())
}

fn require(jobs: &Value) -> Result {
    let plan = &jobs["plan"];
    if plan["result"] != "success" {
        return Err("Plan failed".into());
    }
    let outputs = &plan["outputs"];
    let run = outputs["execute"]
        .as_str()
        .ok_or("Missing run")?
        .parse::<bool>()?;
    let docs = match outputs["profile"].as_str() {
        Some("docs-only") => true,
        Some("full") => false,
        _ => return Err("Invalid profile".into()),
    };
    for name in ["formal", "rust", "web", "docs"] {
        let status = &jobs[name]["result"];
        if !job_passes(
            run,
            docs,
            name == "docs",
            *status == "success",
            *status == "skipped",
        ) {
            return Err(format!("Unexpected {name} result {status}").into());
        }
    }
    Ok(())
}

pub fn aggregate() -> Result {
    require(&serde_json::from_str(&env::var("CI_NEEDS")?)?)
}

pub fn record() -> Result {
    let tree = git(&["rev-parse", "--verify", "HEAD^{tree}"])?;
    if tree != env::var("TREE")? {
        return Err("Checked-out tree differs from plan".into());
    }
    let checkout = git(&["rev-parse", "HEAD"])?;
    require_pull_snapshot(
        Path::new("."),
        &env::var("CI_BASE_SHA")?,
        &env::var("CI_HEAD_SHA")?,
        &checkout,
    )?;
    println!("Verified tree {tree}");
    Ok(())
}

fn deletions(mut caches: Vec<Value>, closed: impl Fn(u64) -> bool) -> Result<Vec<(u64, String)>> {
    caches.sort_by(|a, b| b["created_at"].as_str().cmp(&a["created_at"].as_str()));
    let (mut lean, mut verify) = (0, 0);
    let mut ids = Vec::new();
    for row in caches {
        let reference = row["ref"].as_str().ok_or("Invalid cache ref")?;
        let key = row["key"].as_str().ok_or("Invalid cache key")?;
        let id = row["id"].as_u64().ok_or("Invalid cache id")?;
        let bytes = row["size_in_bytes"].as_u64().ok_or("Invalid cache size")?;
        if !row["created_at"].is_string() {
            return Err("Missing cache timestamp".into());
        }
        let main = reference == "refs/heads/main";
        let pull = reference
            .strip_prefix("refs/pull/")
            .and_then(|s| s.strip_suffix("/merge"))
            .and_then(|n| n.parse().ok());
        let is_lean = key.starts_with("lean-");
        let is_verify = key.starts_with("verify-");
        let newer = if is_lean { &mut lean } else { &mut verify };
        if prune_cache(main, is_lean, is_verify, pull.is_some_and(&closed), *newer) {
            ids.push((id, format!("{id} {key} {reference} {bytes} bytes")));
        }
        if main && (is_lean || is_verify) {
            *newer += 1;
        }
    }
    Ok(ids)
}

pub fn prune() -> Result {
    let repo = env::var("GITHUB_REPOSITORY")?;
    let mut caches = Vec::new();
    for page in 1..=100 {
        let response = api(&format!("actions/caches?per_page=100&page={page}"))?;
        let rows = response["actions_caches"]
            .as_array()
            .ok_or("Invalid cache list")?;
        caches.extend(rows.iter().cloned());
        let total = response["total_count"].as_u64().ok_or("Invalid total")?;
        if caches.len() as u64 == total {
            break;
        }
        if rows.is_empty() || page == 100 {
            return Err("Incomplete cache listing".into());
        }
    }
    let ids = deletions(caches, |n| {
        api(&format!("pulls/{n}")).is_ok_and(|p| p["state"] == "closed")
    })?;
    for (id, entry) in ids {
        println!("Delete {entry}");
        run(command("gh")
            .args([
                "api",
                "-X",
                "DELETE",
                &format!("repos/{repo}/actions/caches/{id}"),
            ])
            .stdout(Stdio::null()))?;
    }
    Ok(())
}

#[path = "ci_tests.rs"]
mod tests;
pub use tests::cases;
