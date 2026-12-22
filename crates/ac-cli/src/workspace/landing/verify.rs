use super::{GitHub, Path, Result, Value, field, generated, get, reserve, rows};

use crate::workspace::{perf::Ci, task_time::timestamp};

#[path = "verify_job.rs"]
mod verify_job;
use verify_job::{recorded_pair, successful_job, verified_tree};

fn timing(run: &Value, jobs: &[Value], pr: u64) -> Option<Ci> {
    if run["run_attempt"] != 1 {
        return None;
    }
    let created = timestamp(run["created_at"].as_str()?)?;
    let mut first = None;
    let mut last = created;
    for job in jobs.iter().filter(|j| j["conclusion"] != "skipped") {
        if job["run_id"] != run["id"]
            || job["run_attempt"] != run["run_attempt"]
            || job["head_sha"] != run["head_sha"]
        {
            return None;
        }
        let start = timestamp(job["started_at"].as_str()?)?;
        let end = timestamp(job["completed_at"].as_str()?)?;
        if start < created || end < start {
            return None;
        }
        first = Some(start.min(first.unwrap_or(start)));
        last = last.max(end);
    }
    let first = first?;
    Some(Ci {
        pr,
        run: run["id"].as_u64()?,
        queue_seconds: (first - created).whole_seconds().try_into().ok()?,
        run_seconds: (last - first).whole_seconds().try_into().ok()?,
    })
}

pub(super) struct Trial {
    pub(super) ci: Option<Ci>,
    pub(super) merge: String,
    pub(super) tree: String,
}

/// A Verify outcome the queue must act on without reading prose. `pending` is in flight and keeps
/// the publication lane; `failure` needs the worker's repair; infra states are reportable failures
/// that must not hold later reports.
#[derive(Debug)]
pub(super) struct CiHold {
    pub state: &'static str,
    pub run_id: Option<String>,
    pub attempt: Option<u64>,
    pub failed_jobs: Vec<String>,
    message: String,
}

impl CiHold {
    fn pending(message: String) -> Self {
        Self {
            state: "pending",
            run_id: None,
            attempt: None,
            failed_jobs: Vec::new(),
            message,
        }
    }

    fn outcome(
        state: &'static str,
        run: (Option<u64>, Option<u64>),
        failed_jobs: Vec<String>,
        message: String,
    ) -> Self {
        Self {
            state,
            run_id: run.0.map(|id| id.to_string()),
            attempt: run.1,
            failed_jobs,
            message,
        }
    }

    pub(super) fn facts(&self) -> serde_json::Value {
        let mut facts = serde_json::json!({"ci": self.state});
        if let Some(run) = &self.run_id {
            facts["run_id"] = serde_json::json!(run);
        }
        if let Some(attempt) = self.attempt {
            facts["run_attempt"] = serde_json::json!(attempt);
        }
        if !self.failed_jobs.is_empty() {
            facts["failed_jobs"] = serde_json::json!(self.failed_jobs);
        }
        facts
    }
}

impl std::fmt::Display for CiHold {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for CiHold {}

fn tested_pair(ci: Option<Ci>, job: &Value, number: u64, head: &str, base: &str) -> Result<Trial> {
    let steps = rows(job, "steps")?;
    if let Some((tested_base, merge)) = recorded_pair(steps, number, head)
        && generated::current_test(
            &Some(head.into()),
            &Some(base.into()),
            &job["head_sha"].as_str().map(str::to_owned),
            &Some(tested_base.into()),
            &Some(merge.into()),
        )
    {
        let tree = verified_tree(steps, head).ok_or("Missing unique Verified tree")?;
        return Ok(Trial {
            ci,
            merge: merge.into(),
            tree: tree.into(),
        });
    }
    Err(
        format!("Verify lacks proof of tested base {base} for PR #{number}. Obtain a fresh PR run")
            .into(),
    )
}

fn jobs_of(gh: &GitHub, run: Option<u64>) -> Result<Vec<Value>> {
    let Some(run) = run else {
        return Ok(Vec::new());
    };
    let data = get(gh, &format!("actions/runs/{run}/jobs?per_page=100"))?;
    Ok(rows(&data, "jobs")?.to_vec())
}

fn require_success(
    gh: &GitHub,
    run: &Value,
    event: &str,
    sha: &str,
    red: Option<&Path>,
) -> Result<()> {
    let conclusion = run["conclusion"].as_str().map(str::to_owned);
    let matches = run["event"] == event
        && run["name"] == "Verify"
        && run["head_sha"] == sha
        && (event != "push" || run["head_branch"] == "main");
    let current = matches && run["status"] == "completed";
    if current
        && generated::main_red(&conclusion)
        && let Some(red) = red
    {
        reserve(red, sha)?;
        return Err("Main is red. Open a broken-main task and await human clearance".into());
    }
    if !generated::ci_success(current, &conclusion) {
        if !matches {
            return Err(CiHold::pending(format!(
                "No matching Verify {event} run for {sha}. Latest result is for {} {} on {} at {}",
                run["name"], run["event"], run["head_branch"], run["head_sha"]
            ))
            .into());
        }
        let status = field(run, "status")?;
        let outcome = conclusion.as_deref().unwrap_or("unavailable");
        if status != "completed" {
            return Err(CiHold::pending(format!(
                "Verify {event} for {sha} has status {status}, conclusion {outcome}"
            ))
            .into());
        }
        // A failed main run is never evidence that this worker needs repair.
        if event == "push" {
            return Err(
                format!("Verify push for {sha} has status {status}, conclusion {outcome}").into(),
            );
        }
        let run_id = run["id"].as_u64();
        let state = match conclusion.as_deref() {
            Some("failure") => "failure",
            Some("cancelled") => "cancelled",
            Some("startup_failure") => "startup_failure",
            Some("timed_out") => "timed_out",
            _ => {
                return Err(format!(
                    "Verify {event} for {sha} has status {status}, conclusion {outcome}"
                )
                .into());
            }
        };
        let failed_jobs = if state == "failure" {
            jobs_of(gh, run_id)?
                .iter()
                .filter(|job| job["conclusion"] == "failure")
                .filter_map(|job| job["name"].as_str().map(str::to_owned))
                .collect()
        } else {
            Vec::new()
        };
        return Err(CiHold::outcome(
            state,
            (run_id, run["run_attempt"].as_u64()),
            failed_jobs,
            format!("Verify {event} for {sha} has status {status}, conclusion {outcome}"),
        )
        .into());
    }
    Ok(())
}

pub(in crate::workspace::landing) enum Stop {
    Unlisted,
    Cancelled,
    Ended(Value),
}

pub(in crate::workspace::landing) fn stop(gh: &GitHub, branch: &str, sha: &str) -> Result<Stop> {
    let path =
        format!("actions/workflows/verify.yml/runs?event=pull_request&head_sha={sha}&per_page=100");
    let runs = get(gh, &path)?;
    let Some(run) = rows(&runs, "workflow_runs")?
        .iter()
        .find(|run| run["head_sha"] == sha && run["head_branch"] == branch)
    else {
        return Ok(Stop::Unlisted);
    };
    let id = run["id"].as_u64().ok_or("Missing Verify run ID")?;
    if run["status"] == "completed" {
        return Ok(Stop::Ended(serde_json::json!({
            "run_id":id.to_string(),"run_attempt":run["run_attempt"]
        })));
    }
    gh.cancel(id)?;
    Ok(Stop::Cancelled)
}

pub(super) fn judged(
    gh: &GitHub,
    git: &Path,
    (task, report): (&str, &str),
    (number, head): (u64, &str),
    pr: &Value,
    view: &Value,
    error: &(dyn std::error::Error + 'static),
) -> Result<Option<Value>> {
    let facts = super::ci_facts(error);
    let pending = facts.as_ref().is_some_and(|f| f["ci"] == "pending");
    if pending {
        super::super::absence::reset(git, task)?;
    }
    let review = match super::receipt(gh, number, head, pr) {
        Ok(review) => review,
        Err(error) if facts.is_some() && !pending && !super::review_pending(&*error) => {
            return Err(error);
        }
        Err(_) => return Ok(None),
    };
    let (verdict, detail) = review.verdict(view, task, report);
    if verdict == "blocker" {
        return Err(super::Blocker(detail).into());
    }
    Ok(facts
        .filter(|_| pending && verdict == "unknown")
        .map(|mut facts| {
            facts["review_request"] = serde_json::json!(detail);
            facts["hold_reason"] = serde_json::json!(error.to_string());
            facts
        }))
}

pub(super) fn verify(
    gh: &GitHub,
    sha: &str,
    pr: Option<(u64, &str)>,
    red: &Path,
) -> Result<Option<Trial>> {
    let event = if pr.is_some() { "pull_request" } else { "push" };
    let query = if pr.is_some() {
        format!("head_sha={sha}")
    } else {
        "branch=main".into()
    };
    let runs = get(
        gh,
        &format!("actions/workflows/verify.yml/runs?event={event}&{query}&per_page=1"),
    )?;
    let Some(run) = rows(&runs, "workflow_runs")?.first() else {
        return Err(CiHold::pending(format!("No Verify {event} run found for {sha}")).into());
    };
    if let Some((number, base)) = pr
        && !rows(run, "pull_requests")?.iter().any(|p| {
            p["number"] == number
                && p["head"]["sha"] == sha
                && p["base"]["ref"] == "main"
                && p["base"]["sha"] == base
        })
    {
        return Err(format!("Verify run does not identify PR #{number} at PR base {base}").into());
    }
    require_success(gh, run, event, sha, pr.is_none().then_some(red))?;
    let id = run["id"].as_u64().ok_or("Missing Verify run ID")?;
    let attempt = run["run_attempt"]
        .as_u64()
        .filter(|n| *n > 0)
        .ok_or("Missing Verify attempt")?;
    let path = format!("actions/runs/{id}");
    if let Some((number, base)) = pr {
        let data = get(gh, &format!("{path}/jobs?per_page=100"))?;
        let aggregate = successful_job(&data, "verify", id, sha, |a| a == attempt)?;
        successful_job(&data, "docs", id, sha, |a| {
            generated::docs_attempt(attempt, a)
        })?;
        return Ok(Some(tested_pair(
            timing(run, rows(&data, "jobs")?, number),
            aggregate,
            number,
            sha,
            base,
        )?));
    }

    if attempt > 1 {
        let latest = get(gh, &format!("{path}/jobs?per_page=100"))?;
        successful_job(&latest, "verify", id, sha, |a| a == attempt)?;
    }
    // The latest success is a prerequisite. Only the original attempt supplies proof.
    let first = format!("{path}/attempts/1");
    let original = get(gh, &first)?;
    require_success(gh, &original, "push", sha, None)?;
    let data = get(gh, &format!("{first}/jobs?per_page=100"))?;
    if original["id"] != id {
        return Err(format!("Missing original Verify push proof for {sha} on run {id}").into());
    }
    successful_job(&data, "verify", id, sha, |a| {
        generated::original_push(original["run_attempt"].as_u64().unwrap_or_default(), a)
    })?;
    Ok(None)
}
