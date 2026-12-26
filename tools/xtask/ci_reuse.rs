use super::super::generated::*;
use super::super::{Result, command, env, output};
use super::verify_job::{recorded_pair, successful_job, verified_tree};
use super::{latest_verify, successful_steps};
use serde_json::{Value, json};
use std::path::Path;

pub(super) const SUITES: [(&str, u64); 4] = [("formal", 1), ("rust", 3), ("web", 2), ("docs", 1)];

fn suite_jobs() -> impl Iterator<Item = String> {
    SUITES.into_iter().flat_map(|(name, parts)| {
        (1..=parts).map(move |part| match parts {
            1 => name.into(),
            _ => format!("{name} ({part})"),
        })
    })
}

fn part_of(parts: u64, text: &str) -> Result<u64> {
    text.parse()
        .ok()
        .filter(|part| (1..=parts).contains(part))
        .ok_or_else(|| format!("Part {text:?} is not one of {parts}").into())
}

pub(in super::super) fn part(suite: &str) -> Result<(u64, u64)> {
    let found = SUITES.into_iter().find(|(name, _)| *name == suite);
    let (_, parts) = found.ok_or("Unknown suite")?;
    Ok((part_of(parts, &env::var("CI_PART")?)?, parts))
}

pub(super) fn matching_run(
    sha: &str,
    base: &str,
    tree: &str,
    number: u64,
    current: Option<u64>,
    get: impl Fn(&str) -> Result<Value>,
) -> Result<Option<u64>> {
    let runs = get(&format!(
        "actions/workflows/verify.yml/runs?head_sha={sha}&event=pull_request&per_page=100"
    ))?;
    let (id, latest) = latest_verify(&runs, sha, number, current)?;
    let green = latest["status"] == "completed" && latest["conclusion"] == "success";
    if !green {
        return Ok(None);
    }
    let attempt = latest["run_attempt"]
        .as_u64()
        .filter(|n| *n > 0)
        .ok_or("Invalid Verify attempt")?;
    let jobs = get(&format!("actions/runs/{id}/jobs?per_page=100"))?;
    let steps = successful_steps(&jobs, "verify", id, attempt, sha)?;
    let same = verified_tree(steps, sha) == Some(tree)
        && recorded_pair(steps, number, sha).is_some_and(|(tested_base, _)| tested_base == base);
    if !ci_reusable(green, same) {
        return Ok(None);
    }
    if current.is_some() {
        for name in suite_jobs() {
            successful_job(&jobs, &name, id, sha, |a| a == attempt)?;
        }
    }
    Ok(Some(id))
}

pub(super) fn workflow_cases() -> Result {
    let workflow = crate::fs::read_to_string(".github/workflows/verify.yml")?;
    let types = workflow
        .lines()
        .skip_while(|l| *l != "  pull_request:")
        .nth(1)
        .and_then(|l| l.trim().strip_prefix("types: ["))
        .and_then(|l| l.strip_suffix(']'))
        .ok_or("pull_request lacks types")?;
    for kind in ["opened", "synchronize", "reopened", "ready_for_review"] {
        assert!(
            types.split(',').any(|t| t.trim() == kind),
            "pull_request types lack {kind}"
        );
    }
    assert!(workflow.contains("CI_PR_NUMBER: ${{ github.event.pull_request.number }}"));
    for (name, parts) in SUITES.into_iter().filter(|(_, parts)| *parts > 1) {
        let (_, job) = workflow
            .split_once(&format!("\n  {name}:\n"))
            .ok_or("Missing suite job")?;
        let job = job.split("\n\n").next().unwrap_or_default();
        let list: Vec<_> = (1..=parts).map(|part| part.to_string()).collect();
        assert!(
            job.contains(&format!("part: [{}]\n", list.join(", ")))
                && job.contains("CI_PART: ${{ matrix.part }}"),
            "verify.yml must start each of the {parts} {name} parts"
        );
        assert!(list.iter().all(|text| part_of(parts, text).is_ok()));
        for bad in ["", "0", "all", &(parts + 1).to_string()] {
            assert!(part_of(parts, bad).is_err(), "{bad}");
        }
    }
    Ok(())
}

pub(super) fn reuse_cases(
    dir: &Path,
    base: &str,
    head: &str,
    before: &str,
    moved: &str,
    after: &str,
) -> Result {
    let tree = |rev: &str| {
        output(
            command("git")
                .current_dir(dir)
                .args(["rev-parse", &format!("{rev}^{{tree}}")]),
        )
    };
    let old = tree(before)?;
    let new = tree(after)?;
    let step = |name: String| json!({"name":name,"status":"completed","conclusion":"success"});
    let job = |name: &str| json!({"name":name,"run_id":5,"run_attempt":1,"head_sha":head,"status":"completed","conclusion":"success"});
    let mut verify = job("verify");
    verify["steps"] = json!([
        step(format!("Verified tree {old}")),
        step(format!("Record tree for PR #7 base {base} merge {before}"))
    ]);
    let mut jobs = vec![verify];
    jobs.extend(
        [
            "formal", "docs", "web (1)", "web (2)", "rust (1)", "rust (2)", "rust (3)",
        ]
        .map(job),
    );
    let check = |base: &str, tree: &str, jobs: &[Value]| {
        matching_run(head, base, tree, 7, Some(9), |path| {
            if path.starts_with("actions/workflows/verify.yml/runs?") {
                let run = |id, status: &str| json!({"name":"Verify","event":"pull_request","head_sha":head,"id":id,"run_attempt":1,"status":status,"conclusion":"success","pull_requests":[{"number":7}]});
                Ok(
                    json!({"total_count":2,"workflow_runs":[run(9,"in_progress"),run(5,"completed")]}),
                )
            } else {
                assert_eq!(path, "actions/runs/5/jobs?per_page=100");
                Ok(json!({"total_count":jobs.len(),"jobs":jobs}))
            }
        })
    };
    let plan = |base, merge, tree, draft| {
        super::classify(
            dir,
            "pull_request",
            draft,
            (base, head, merge),
            false,
            || check(base, tree, &jobs).unwrap(),
        )
    };
    assert_eq!(plan(base, before, &old, false)?["profile"], "docs-only");
    assert_eq!(plan(base, before, &old, false)?["reused"], 5);
    assert_eq!(plan(base, before, &old, true)?["run"], false);
    assert_eq!(check(base, &new, &jobs)?, None);
    assert_eq!(check(moved, &old, &jobs)?, None);
    assert_eq!(plan(moved, after, &new, false)?["profile"], "full");
    assert_eq!(check(moved, &new, &jobs)?, None);
    for i in 1..jobs.len() {
        jobs[i]["conclusion"] = json!("skipped");
        assert!(check(base, &old, &jobs).is_err());
        jobs[i]["conclusion"] = json!("success");
    }
    Ok(())
}
