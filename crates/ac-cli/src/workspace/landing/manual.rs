use super::{Result, external, generated, github::GitHub, github_publish, oid, screens};
use crate::workspace::{client, worker};
use serde_json::{Value, json};
use std::{fs, io::Write, path::Path};

pub(super) const REPO: &str = "spilist/agent-company";
pub(super) const PENDING: &str = ".git/ac-landing-pending";

fn github() -> GitHub<'static> {
    GitHub {
        repository: REPO,
        executable: Path::new("gh"),
    }
}

fn field<'a>(v: &'a Value, key: &str) -> Result<&'a str> {
    Ok(v[key]
        .as_str()
        .filter(|s| !s.is_empty())
        .ok_or_else(|| format!("Missing {key}"))?)
}

fn rows<'a>(v: &'a Value, key: &str) -> Result<&'a [Value]> {
    Ok(v[key].as_array().ok_or_else(|| format!("Missing {key}"))?)
}

fn pull(gh: &GitHub, number: u64, head: &str) -> Result<Value> {
    let pr = gh.pull(number)?;
    if !oid(head)
        || pr["number"] != number
        || pr["head"]["sha"] != head
        || pr["head"]["repo"]["full_name"] != REPO
        || pr["base"]["repo"]["full_name"] != REPO
        || pr["base"]["ref"] != "main"
        || !oid(field(&pr["base"], "sha")?)
        || pr["state"] != "open"
        || pr["draft"] != false
    {
        return Err("Expected an open, ready pull request to main at the exact report head".into());
    }
    Ok(pr)
}

#[derive(Debug)]
pub(super) struct Blocker(String);

impl std::fmt::Display for Blocker {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for Blocker {}

struct Receipt {
    evidence: Value,
    legacy: Value,
    clear: bool,
}

impl Receipt {
    fn matches(&self, recorded: &Value) -> bool {
        self.evidence == *recorded
            || self.legacy == *recorded
            || (self.clear
                && review_key(&self.evidence).is_some_and(|key| review_key(recorded) == Some(key)))
    }
}

fn receipt(gh: &GitHub, number: u64, head: &str, pr: &Value) -> Result<Receipt> {
    let items = gh.issue_comments(number)?;
    let author = field(&pr["user"], "login")?;
    let comments = external::comments_from_api(&items);
    let base = field(&pr["base"], "sha")?;
    let review = external::review_for(head, Some(base), &comments, author)
        .ok_or("No complete Independent review · Ready for this head and base yet")?;
    let comment = &items[review.index];
    if comment["user"]["login"] != "spilist" {
        return Err("Unrecognized independent review account".into());
    }
    let id = comment["id"].as_u64().ok_or("Missing review identity")?;
    if !review.passed() {
        return Err(Blocker(format!(
            "Reviewed head: {head}, Blocker {}, {} answered. See PR #{number} comment {id}. {}",
            review.blockers,
            review.answers.len(),
            review.samples.join("\n")
        ))
        .into());
    }
    let digest = crate::storage::digest(comments[review.index].body.as_bytes());
    let answers = serde_json::to_string(&review.answers)?;
    let observation = format!(
        "Reviewed head: {head}, Blocker {}, answers {answers}",
        review.blockers
    );
    let evidence = |scope: &str| {
        json!({
            "reference": format!("https://github.com/{REPO}/pull/{number}#issuecomment-{id}"),
            "observation": format!("{observation}{scope}, review SHA256 {digest}")
        })
    };
    Ok(Receipt {
        evidence: evidence(&format!(", Base: {base}")),
        legacy: evidence(""),
        clear: review.blockers == 0,
    })
}

fn review_key(receipt: &Value) -> Option<(&str, &str)> {
    let reference = receipt["reference"].as_str()?;
    let (observation, digest) = receipt["observation"]
        .as_str()?
        .rsplit_once(", review SHA256 ")?;
    (digest.len() == 64 && digest.bytes().all(|b| b.is_ascii_hexdigit()))
        .then_some((reference, observation))
}

pub fn review(number: u64, head: &str) -> Result<Value> {
    let gh = github();
    Ok(receipt(&gh, number, head, &pull(&gh, number, head)?)?.evidence)
}

fn get(gh: &GitHub, path: &str) -> Result<Value> {
    gh.request("GET", &format!("repos/{REPO}/{path}"), None)
}

fn screen_files(gh: &GitHub, number: u64, pr: &Value) -> Result<bool> {
    let total = pr["changed_files"]
        .as_u64()
        .filter(|n| (1..=3000).contains(n))
        .ok_or("Unknown or incomplete pull request file list")?;
    let mut web = false;
    let mut paths = std::collections::HashSet::new();
    for page in 1..=total.div_ceil(100) {
        let files = gh.file_names(number, page)?;
        for file in &files {
            let name = field(file, "filename")?;
            let previous = match file.get("previous_filename") {
                None | Some(Value::Null) if field(file, "status")? != "renamed" => None,
                _ => Some(field(file, "previous_filename")?),
            };
            web |= [Some(name), previous].into_iter().flatten().any(|path| {
                let web_input =
                    path.starts_with("web/") || path.starts_with("vendor/overlord/web/");
                generated::screen_path(web_input, path.ends_with(".md"))
            });
            paths.insert(name.to_owned());
        }
    }
    if paths.len() as u64 != total {
        return Err("Incomplete pull request file list".into());
    }
    Ok(web)
}

fn reserve(path: &Path, value: impl std::fmt::Display) -> Result<()> {
    let mut file = fs::File::create_new(path)?;
    writeln!(file, "{value}")?;
    file.sync_all()?;
    fs::File::open(path.parent().ok_or("Missing reservation directory")?)?.sync_all()?;
    Ok(())
}

struct Trial {
    merge: String,
    tree: String,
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

fn verify(gh: &GitHub, sha: &str, pr: Option<(u64, &str)>, red: &Path) -> Result<Option<Trial>> {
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

pub(super) fn report<'a>(view: &'a Value, task: &str) -> Result<&'a Value> {
    let actor = field(view, "actor")?;
    let entry = rows(&view["journal"], "tasks")?
        .iter()
        .find(|t| t["id"] == task)
        .ok_or("Unknown task")?;
    let report = rows(entry, "reports")?
        .last()
        .ok_or("Missing worker report")?;
    let thread = rows(view, "threads")?
        .iter()
        .find(|t| t["id"] == task)
        .ok_or("Missing task conversation")?;
    if view["main_brief"]["main_session"] != actor
        || worker::repository(view, &json!(task))? != "ac"
        || entry["state"]["phase"] != "reported"
        || report["outcome"] != "delivered"
        || thread["basis"]["task"]["report"] != field(report, "id")?
        || report["gate"]["status"] != "pass"
    {
        return Err(
            "Current main and a current delivered ac report with passing verification are required"
                .into(),
        );
    }
    Ok(report)
}

#[cfg(test)]
fn decision(
    view: &Value,
    task: &str,
    report: &Value,
    screens: &Value,
    requested: bool,
) -> Result<bool> {
    decision_for(
        view,
        task,
        report,
        screens,
        requested,
        field(report, "commit")?,
    )
}

fn decision_for(
    view: &Value,
    task: &str,
    report: &Value,
    screens: &Value,
    requested: bool,
    head: &str,
) -> Result<bool> {
    let target = json!({"kind":"task","id":task});
    let mut pending = false;
    let mut answer = None;
    let expected = format!("Install {head}");
    for q in rows(view, "questions")? {
        let direct = q["thread"] == task;
        let related = direct || rows(q, "affects")?.contains(&target);
        let superseded = !q["superseded_by"].is_null();
        pending |= generated::blocks_landing(
            related,
            superseded,
            q["answer"].is_null(),
            q["current"] == true,
            q["state"] == "mending",
        );
        let same = direct && q["basis"]["task"]["report"] == report["id"];
        let install_option = same && rows(q, "options")?.contains(&json!(expected));
        let approved = install_option
            && screens::illustrated(screens, q)
            && q["state"] == "answered"
            && rows(view, "comments")?.iter().any(|c| {
                c["thread"] == task
                    && c["actor"] == "commander"
                    && c["id"] == q["answer"]
                    && c["body"] == expected
            });
        answer = generated::latest_decision(
            answer,
            same,
            superseded,
            q["respondent"] == "commander",
            install_option,
            approved,
        );
    }
    Ok(generated::decision_clear(
        pending,
        screens::changed(screens).unwrap_or(false),
        requested || answer.is_some(),
        answer.unwrap_or(false),
    ))
}

fn attempt(
    gh: &GitHub,
    pending: &Path,
    task: &str,
    number: u64,
    requested: bool,
    state: impl FnMut() -> Result<Value>,
) -> Result<Value> {
    submit(gh, pending, task, number, requested, None, state)
}

pub(super) struct Integration<'a> {
    pub work: &'a super::Work,
    pub head: &'a str,
    pub base: &'a str,
    pub tree: &'a str,
}

pub(super) fn submit(
    gh: &GitHub,
    pending: &Path,
    task: &str,
    number: u64,
    requested: bool,
    integration: Option<&Integration<'_>>,
    mut state: impl FnMut() -> Result<Value>,
) -> Result<Value> {
    let red = pending.with_extension("red");
    if red.try_exists()? {
        return Err("Main was red. Human clearance required".into());
    }
    if pending.try_exists()? {
        return Err(
            "Landing held. Inspect .git/ac-landing-pending and run ac worker merged".into(),
        );
    }
    let first = state()?;
    let original = report(&first, task)?;
    let reported = field(original, "commit")?;
    let head = integration.map_or(reported, |i| i.head);
    let pr = pull(gh, number, head)?;
    let base = field(&pr["base"], "sha")?;
    if let Some(i) = integration
        && (i.work.commit != reported || i.work.report != original["id"] || i.base != base)
    {
        return Err("Integration no longer matches this report and base".into());
    }
    let screen = screen_files(gh, number, &pr)?;
    let tested = verify(gh, head, Some((number, base)), &red)?.ok_or("Missing tested merge")?;
    if integration.is_some_and(|i| i.tree != tested.tree) {
        return Err("Verify tree differs from the reviewed integration".into());
    }
    let pair = screens::Pair {
        base,
        head,
        merge: &tested.merge,
        tree: &tested.tree,
    };
    let screens = screens::read(pending.parent().ok_or("No hold directory")?, &pair, screen)?;
    verify(gh, base, None, &red)?;
    let first_review = receipt(gh, number, head, &pr)?;
    let latest = pull(gh, number, head)?;
    let view = state()?;
    let current = report(&view, task)?;
    let clear = decision_for(&view, task, current, &screens, requested, head)?;
    let mergeable = latest["mergeable"] == true;
    let same_base = latest["base"]["sha"] == base;
    let recorded = rows(current, "evidence")?;
    let refreshed = same_base
        .then(|| receipt(gh, number, head, &latest))
        .transpose()?;
    let reviewed = refreshed.as_ref().is_some_and(|last| {
        if integration.is_some() {
            return last.matches(&first_review.evidence);
        }
        recorded
            .iter()
            .any(|row| first_review.matches(row) && last.matches(row))
    });
    if !generated::manual_clear(
        current == original,
        clear,
        same_base,
        mergeable,
        reviewed,
        latest["head"]["sha"] == head,
    ) {
        return Err(format!("Merge held. Report unchanged={}, decision clear={clear}, base verified={same_base}, mergeable={mergeable}, review evidence matches={reviewed}",current == original).into());
    }
    let refreshed = refreshed.ok_or("Missing final review")?.evidence;
    let mut reservation = json!({"task":task,"report":current["id"],"pr":number,"head":head,"base":base,"review":refreshed,"screens":screens});
    if integration.is_some() {
        reservation["reported"] = json!(reported);
        reservation["tree"] = json!(tested.tree);
    }
    reserve(pending, &reservation)?;
    let outcome = gh.merge_head(number, head);
    let sha = confirmed(gh, &reservation)?;
    if let Ok(Some(returned)) = outcome
        && returned != sha
    {
        return Err("Conflicting merge observations. Keep landing held".into());
    }
    Ok(
        json!({"merged":sha,"review":refreshed,"screens":screens,"next":"Run ac worker merged before installation. Keep the hold through upgrade."}),
    )
}

fn confirmed(gh: &GitHub, reservation: &Value) -> Result<String> {
    let number = reservation["pr"].as_u64().ok_or("Missing reserved PR")?;
    let pr = gh.pull(number)?;
    if pr["number"] != number
        || pr["merged"] != true
        || pr["head"]["sha"] != reservation["head"]
        || pr["base"]["ref"] != "main"
        || !pr["merge_commit_sha"].as_str().is_some_and(oid)
    {
        return Err(
            "Merge unconfirmed. Keep landing held and recheck with ac worker merged".into(),
        );
    }
    let sha = field(&pr, "merge_commit_sha")?;
    let commit = get(gh, &format!("git/commits/{sha}"))?;
    let parents = rows(&commit, "parents")?;
    if commit["sha"] != sha
        || parents.len() != 2
        || parents[0]["sha"] != field(reservation, "base")?
        || parents[1]["sha"] != field(reservation, "head")?
    {
        return Err(
            "Merge parents differ from the reserved base and head. Keep landing held".into(),
        );
    }
    let expected = (!reservation["screens"].is_null())
        .then(|| field(&reservation["screens"], "tree").map(str::to_owned))
        .transpose()?;
    let actual = commit["tree"]["sha"].as_str().map(str::to_owned);
    if !reservation["reported"].is_null() {
        let tree = field(reservation, "tree")?;
        if !oid(tree) || actual.as_deref() != Some(tree) {
            return Err("Merge tree differs from the verified integration".into());
        }
        let mut reviewed = pr.clone();
        reviewed["base"]["sha"] = reservation["base"].clone();
        if !receipt(gh, number, field(reservation, "head")?, &reviewed)?
            .matches(&reservation["review"])
        {
            return Err("Integrated review changed after reservation".into());
        }
    }
    if !generated::captured_tree(&expected, &actual) {
        return Err("Merge tree differs from the photographed tree. Keep landing held".into());
    }
    Ok(sha.into())
}

pub fn land(endpoint: &str, key: &Path, task: &str, number: u64, mode: &str) -> Result<Value> {
    let requested = match mode {
        "routine" => false,
        "decision" => true,
        _ => return Err("Select routine or decision".into()),
    };
    github_publish::verify_remote(Path::new("git"), Path::new("."), REPO)?;
    attempt(
        &github(),
        Path::new(PENDING),
        task,
        number,
        requested,
        || client::json_call(endpoint, key, "state", None),
    )
}

pub fn merged() -> Result<Value> {
    check_merged(&github(), Path::new(PENDING))
}

pub(super) fn check_merged(gh: &GitHub, pending: &Path) -> Result<Value> {
    let red = pending.with_extension("red");
    if red.try_exists()? {
        return Err("Main was red. Human clearance required".into());
    }
    let reservation: Value = serde_json::from_slice(&fs::read(pending)?)?;
    let sha = confirmed(gh, &reservation)?;
    verify(gh, &sha, None, &red)?;
    Ok(json!({"merged":sha,"push":"success"}))
}

#[cfg(test)]
#[path = "manual_tests.rs"]
mod tests;
