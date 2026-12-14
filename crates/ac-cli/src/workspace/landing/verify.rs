use super::{GitHub, Path, Result, Value, field, generated, get, oid, reserve, rows};

use crate::workspace::{perf::Ci, task_time::timestamp};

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
    pub failed_jobs: Vec<String>,
    message: String,
}

impl CiHold {
    fn pending(message: String) -> Self {
        Self {
            state: "pending",
            run_id: None,
            failed_jobs: Vec::new(),
            message,
        }
    }

    fn outcome(
        state: &'static str,
        run_id: Option<u64>,
        failed_jobs: Vec<String>,
        message: String,
    ) -> Self {
        Self {
            state,
            run_id: run_id.map(|id| id.to_string()),
            failed_jobs,
            message,
        }
    }

    pub(super) fn facts(&self) -> serde_json::Value {
        let mut facts = serde_json::json!({"ci": self.state});
        if let Some(run) = &self.run_id {
            facts["run_id"] = serde_json::json!(run);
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
    let prefix = format!("Record tree for PR #{number} base ");
    let mut stamps = rows(job, "steps")?.iter().filter_map(|step| {
        let name = step["name"].as_str()?.strip_prefix(&prefix)?;
        (step["conclusion"] == "success").then_some(name)
    });
    if let Some((tested_base, merge)) = stamps.next().and_then(|s| s.split_once(" merge "))
        && stamps.next().is_none()
        && oid(merge)
        && generated::current_test(
            &Some(head.into()),
            &Some(base.into()),
            &job["head_sha"].as_str().map(str::to_owned),
            &Some(tested_base.into()),
            &Some(merge.into()),
        )
    {
        let mut trees = rows(job, "steps")?.iter().filter_map(|step| {
            let tree = step["name"].as_str()?.strip_prefix("Verified tree ")?;
            (step["conclusion"] == "success").then_some(tree)
        });
        let tree = trees
            .next()
            .filter(|s| oid(s) && trees.next().is_none())
            .ok_or("Missing unique Verified tree")?;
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
            run_id,
            failed_jobs,
            format!("Verify {event} for {sha} has status {status}, conclusion {outcome}"),
        )
        .into());
    }
    Ok(())
}

fn passed<'a>(data: &'a Value, id: u64, sha: &str, name: &str) -> Result<&'a Value> {
    let jobs = rows(data, "jobs")?;
    if data["total_count"] != jobs.len() {
        return Err(format!("Incomplete jobs for Verify run {id}").into());
    }
    let mut candidates = jobs.iter().filter(|j| j["name"] == name);
    candidates
        .next()
        .filter(|j| {
            j["conclusion"] == "success" && j["head_sha"] == sha && candidates.next().is_none()
        })
        .ok_or_else(|| {
            format!("Verify run {id} lacks a unique successful {name} job for {sha}").into()
        })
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
    let path = format!("actions/runs/{id}");
    if let Some((number, base)) = pr {
        let data = get(gh, &format!("{path}/jobs?per_page=100"))?;
        let aggregate = passed(&data, id, sha, "verify")?;
        passed(&data, id, sha, "docs")?;
        return Ok(Some(tested_pair(
            timing(run, rows(&data, "jobs")?, number),
            aggregate,
            number,
            sha,
            base,
        )?));
    }

    let attempt = run["run_attempt"]
        .as_u64()
        .filter(|n| *n > 0)
        .ok_or("Missing Verify push attempt")?;
    if attempt > 1 {
        let latest = get(gh, &format!("{path}/jobs?per_page=100"))?;
        let job = passed(&latest, id, sha, "verify")?;
        if job["run_id"] != id || job["run_attempt"] != attempt {
            return Err(format!("Mismatched Verify job for run {id} attempt {attempt}").into());
        }
    }
    // The latest success is a prerequisite. Only the original attempt supplies proof.
    let first = format!("{path}/attempts/1");
    let original = get(gh, &first)?;
    require_success(gh, &original, "push", sha, None)?;
    let data = get(gh, &format!("{first}/jobs?per_page=100"))?;
    let aggregate = passed(&data, id, sha, "verify")?;
    if original["id"] != id
        || aggregate["run_id"] != id
        || !generated::original_push(
            original["run_attempt"].as_u64().unwrap_or_default(),
            aggregate["run_attempt"].as_u64().unwrap_or_default(),
        )
    {
        return Err(format!("Missing original Verify push proof for {sha} on run {id}").into());
    }
    Ok(None)
}
