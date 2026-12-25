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
#[path = "manual_receipt.rs"]
mod receipts;
use receipts::receipt;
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
                let web_input = path.starts_with("web/")
                    || path.starts_with("vendor/overlord/web/")
                    || matches!(
                        path,
                        "package.json" | "pnpm-lock.yaml" | "pnpm-workspace.yaml"
                    );
                generated::screen_path(
                    web_input,
                    path.ends_with(".md"),
                    path.starts_with("web/tests/"),
                )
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

#[path = "verify.rs"]
mod verification;
use verification::verify;
pub(in crate::workspace::landing) use verification::{Stop, stop};

/// A pending external review is in-flight work: the queue keeps the publication lane for it.
pub(super) fn review_pending(error: &(dyn std::error::Error + 'static)) -> bool {
    error.downcast_ref::<external::ReviewPending>().is_some()
}

/// Structured Verify facts for a failure the queue can act on without reading prose.
pub(super) fn ci_facts(error: &(dyn std::error::Error + 'static)) -> Option<Value> {
    error
        .downcast_ref::<verification::CiHold>()
        .map(verification::CiHold::facts)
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

#[path = "manual_decision.rs"]
mod decision;
pub(in crate::workspace) use decision::report_wait;
pub(super) use decision::{decision_for, installation};

#[cfg(test)]
fn attempt(
    gh: &GitHub,
    pending: &Path,
    task: &str,
    number: u64,
    requested: bool,
    state: impl FnMut() -> Result<Value>,
) -> Result<Value> {
    submit(
        gh,
        pending,
        task,
        number,
        requested,
        Source::Manual(None),
        state,
    )
}

pub(super) struct Integration<'a> {
    pub work: &'a super::Work,
    pub head: &'a str,
    pub base: &'a str,
    pub tree: &'a str,
    pub final_check: bool,
    pub resumed: bool,
}

pub(super) enum Source<'a> {
    Manual(Option<(&'a str, &'a Value)>),
    Queue(&'a Integration<'a>),
}

pub(super) fn submit(
    gh: &GitHub,
    pending: &Path,
    task: &str,
    number: u64,
    requested: bool,
    source: Source<'_>,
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
    let (integration, supplement) = match source {
        Source::Manual(review) => (None, review),
        Source::Queue(i) => (Some(i), None),
    };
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
    let git = pending.parent().ok_or("No hold directory")?;
    let tested = verify(gh, head, Some((number, base)), &red);
    // Spend a pending poll on the review instead of listing files. This notice
    // grants nothing. The successful path reads the whole discussion again.
    if integration.is_some()
        && let Err(error) = &tested
    {
        let work = (task, field(original, "id")?);
        if let Some(facts) =
            verification::judged(gh, git, work, (number, head), &pr, &first, &**error)?
        {
            return Ok(facts);
        }
    }
    let tested = tested?.ok_or("Missing tested merge")?;
    let screen = screen_files(gh, number, &pr)?;
    if integration.is_some_and(|i| i.tree != tested.tree) {
        return Err("Verify tree differs from the reviewed integration".into());
    }
    let pair = screens::Pair {
        base,
        head,
        merge: &tested.merge,
        tree: &tested.tree,
    };
    let read_review = |pull: &Value| match integration {
        Some(i) => super::absence::collect(gh, git, i.work, number, head, base),
        None => receipt(gh, number, head, pull),
    };
    if integration.is_some() && screens::missing(git, &pair, screen)? {
        verify(gh, base, None, &red)?;
        read_review(&pr)?;
        if let Err(error) = screens::prepare(git, number, &pair) {
            return Ok(
                json!({"terminal_hold":format!("Screen comparison for {} failed. {error}", pair.merge)}),
            );
        }
        return Ok(json!({"captured":pair.merge}));
    }
    let screens = screens::read(git, &pair, screen)?;
    verify(gh, base, None, &red)?;
    let first_review = read_review(&pr)?;
    let latest = pull(gh, number, head)?;
    let mergeable = latest["mergeable"] == true;
    let same_base = latest["base"]["sha"] == base;
    let refreshed = same_base.then(|| read_review(&latest)).transpose()?;
    let view = state()?;
    let current = report(&view, task)?;
    let clear = decision_for(&view, task, current, &screens, requested, head)?;
    let recorded = rows(current, "evidence")?;
    if let Some(last) = &refreshed {
        let (verdict, detail) = last.verdict(&view, task, field(current, "id")?);
        match verdict.as_str() {
            "pass" => (),
            "blocker"
                if integration.is_some()
                    && (current != original || !last.matches(&first_review.evidence)) =>
            {
                return Err("Report or review changed during verification".into());
            }
            "blocker" => return Err(Blocker(detail).into()),
            _ if integration.is_some() => {
                let choice = installation(&view, task, current, &screens, requested, head)?;
                let id = field(current, "id")?;
                let resumed = integration.is_some_and(|i| i.resumed);
                if generated::serial_review_wait(
                    !last.internal(),
                    !super::external::judged(&view, task, id)
                        || resumed && last.undecided(&view, task, id),
                    last.matches(&first_review.evidence),
                    current == original && same_base && latest["head"]["sha"] == head,
                    mergeable,
                    (choice.clear || choice.needs_main) && !choice.open_offer,
                ) {
                    let decided = super::external::decided(&first, task, id);
                    return Ok(
                        json!({"review_wait":true,"review":last.evidence,"decided":decided,
                        "head":head,"base":base,"screens":screens,"review_request":detail}),
                    );
                }
                return Ok(json!({"review_request":detail}));
            }
            _ => return Err(detail.into()),
        }
    }
    let reviewed = refreshed.as_ref().is_some_and(|last| {
        if integration.is_some() {
            return last.matches(&first_review.evidence);
        }
        if let Some((id, row)) = supplement {
            return current["id"] == id
                && current["actor"] == view["actor"]
                && first["actor"] == view["actor"]
                && *row == first_review.evidence
                && *row == last.evidence
                && recorded
                    .iter()
                    .any(|old| receipts::renewed(old, last, head, base));
        }
        recorded
            .iter()
            .any(|row| first_review.matches(row) && last.matches(row))
    });
    let allowed = |decision| {
        generated::manual_clear(
            current == original,
            decision,
            same_base,
            mergeable,
            reviewed,
            latest["head"]["sha"] == head,
        )
    };
    if !allowed(clear) {
        let evidence = if screens.is_null() {
            String::new()
        } else {
            format!(". See .git/ac-screens/{}/screens.json", pair.merge)
        };
        let reason = format!(
            "Merge held. Report unchanged={}, decision clear={clear}, base verified={same_base}, mergeable={mergeable}, review evidence matches={reviewed}{evidence}",
            current == original
        );
        if integration.is_some() && allowed(true) {
            let id = field(current, "id")?;
            if !external::main_decided(&view, task, id)
                && let Some(last) = &refreshed
            {
                return Ok(
                    json!({"review_wait":true,"review":last.evidence,"head":head,"base":base,"screens":screens,"review_request":last.request(task,id,None)}),
                );
            }
            return Ok(
                json!({"ready":false,"review":first_review.evidence,"head":head,"base":base,"screens":screens,"reason":reason}),
            );
        }
        if integration.is_some() && (!same_base || latest["mergeable"] == false) {
            return Ok(json!({"terminal_hold":reason}));
        }
        return Err(reason.into());
    }
    if integration.is_some_and(|i| !i.final_check) {
        return Ok(json!({"ready":true,"head":head,"base":base,"screens":screens}));
    }
    let refreshed = refreshed.ok_or("Missing final review")?.evidence;
    let mut reservation = json!({"task":task,"report":current["id"],"pr":number,"head":head,"base":base,"review":refreshed,"screens":screens});
    if let Some(ci) = tested.ci {
        reservation["ci"] = json!(ci);
    }
    reservation["tree"] = json!(tested.tree);
    if integration.is_some() {
        reservation["reported"] = json!(reported);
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
    }
    if !generated::captured_tree(&expected, &actual) {
        return Err("Merge tree differs from the photographed tree. Keep landing held".into());
    }
    Ok(sha.into())
}

pub fn land(
    endpoint: &str,
    key: &Path,
    task: &str,
    number: u64,
    mode: &str,
    options: &[&str],
) -> Result<Value> {
    let requested = match mode {
        "routine" => false,
        "decision" => true,
        _ => return Err("Select routine or decision".into()),
    };
    github_publish::verify_remote(Path::new("git"), Path::new("."), REPO)?;
    let renewed: Option<(&str, Value)> = match options {
        [] => None,
        ["--review", id, file] => Some((
            *id,
            serde_json::from_reader(crate::storage::open_regular(Path::new(file), false)?)?,
        )),
        _ => return Err("Expected --review REPORT FILE".into()),
    };
    submit(
        &github(),
        Path::new(PENDING),
        task,
        number,
        requested,
        Source::Manual(renewed.as_ref().map(|(id, row)| (*id, row))),
        || client::json_call(endpoint, key, "state", None),
    )
}

pub(crate) fn installed_ci(merge: &str) -> Option<crate::workspace::perf::Ci> {
    let held = crate::storage::open_regular(Path::new(PENDING), false).ok()?;
    let hold: Value = serde_json::from_reader(held).ok()?;
    matching_ci(&hold, merge)
}

fn matching_ci(hold: &Value, merge: &str) -> Option<crate::workspace::perf::Ci> {
    let ci = serde_json::from_value::<crate::workspace::perf::Ci>(hold["ci"].clone()).ok()?;
    let expected = format!(
        "{} {} {}",
        hold["tree"].as_str()?,
        hold["base"].as_str()?,
        hold["head"].as_str()?
    );
    (hold["pr"] == ci.pr && merge == expected).then_some(ci)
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
pub(super) mod tests;
