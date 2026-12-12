use super::{GitHub, Path, Result, Value, field, generated, get, oid, reserve, rows};

pub(super) struct Trial {
    pub(super) merge: String,
    pub(super) tree: String,
}

fn tested_pair(job: &Value, number: u64, head: &str, base: &str) -> Result<Trial> {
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
            merge: merge.into(),
            tree: tree.into(),
        });
    }
    Err(
        format!("Verify lacks proof of tested base {base} for PR #{number}. Obtain a fresh PR run")
            .into(),
    )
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
        return Err(format!("No Verify {event} run found for {sha}").into());
    };
    let conclusion = run["conclusion"].as_str().map(str::to_owned);
    let matches = run["event"] == event
        && run["name"] == "Verify"
        && run["head_sha"] == sha
        && (pr.is_some() || run["head_branch"] == "main");
    let current = matches && run["status"] == "completed";
    if current && pr.is_none() && generated::main_red(&conclusion) {
        reserve(red, sha)?;
        return Err("Main is red. Open a broken-main task and await human clearance".into());
    }
    if !generated::ci_success(current, &conclusion) {
        if !matches {
            return Err(format!(
                "No matching Verify {event} run for {sha}. Latest result is for {} {} on {} at {}",
                run["name"], run["event"], run["head_branch"], run["head_sha"]
            )
            .into());
        }
        let status = field(run, "status")?;
        let outcome = conclusion.as_deref().unwrap_or("unavailable");
        return Err(
            format!("Verify {event} for {sha} has status {status}, conclusion {outcome}").into(),
        );
    }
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
    let id = run["id"].as_u64().ok_or("Missing Verify run ID")?;
    let data = get(gh, &format!("actions/runs/{id}/jobs?per_page=100"))?;
    let jobs = rows(&data, "jobs")?;
    let passed = |name: &str| -> Result<&Value> {
        let mut candidates = jobs.iter().filter(|j| j["name"] == name);
        candidates
            .next()
            .filter(|j| {
                j["conclusion"] == "success" && j["head_sha"] == sha && candidates.next().is_none()
            })
            .ok_or_else(|| {
                format!("Verify run {id} lacks a unique successful {name} job for {sha}").into()
            })
    };
    if data["total_count"] != jobs.len() {
        return Err(format!("Incomplete jobs for Verify run {id}").into());
    }
    let aggregate = passed("verify")?;
    if let Some((number, base)) = pr {
        passed("docs")?;
        return Ok(Some(tested_pair(aggregate, number, sha, base)?));
    }
    Ok(None)
}
