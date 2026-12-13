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

#[path = "verify.rs"]
mod verification;
use verification::verify;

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

/// Whether the commander's linked answer to `q` chose exactly `option`, directly or by recognition.
fn commander_chose(view: &Value, task: &str, q: &Value, option: &str) -> Result<bool> {
    Ok(q["state"] == "answered"
        && rows(view, "comments")?.iter().any(|c| {
            c["thread"] == task
                && c["actor"] == "commander"
                && c["id"] == q["answer"]
                && (if q["recognition"].is_null() {
                    c["body"] == option
                } else {
                    q["recognition"]["choice"] == option
                        && c["amended"].is_null()
                        && c["source"]["snapshot"].is_string()
                        && c["source"]["snapshot"] == q["recognition"]["digest"]
                })
        }))
}

/// The install option a question offers, `Install <commit>`, if any.
fn install_option(q: &Value) -> Result<Option<&str>> {
    Ok(rows(q, "options")?.iter().find_map(|o| {
        o.as_str()
            .filter(|o| o.strip_prefix("Install ").is_some_and(super::oid))
    }))
}

pub(super) fn decision_for(
    view: &Value,
    task: &str,
    report: &Value,
    screens: &Value,
    requested: bool,
    head: &str,
) -> Result<bool> {
    let target = json!({"kind":"task","id":task});
    let comments = rows(view, "comments")?;
    let comment = |id: &Value| comments.iter().find(|c| c["thread"] == task && c["id"] == *id);
    let questions = rows(view, "questions")?;
    let mut pending = false;
    let mut unsettled = false;
    let mut held = None;
    let mut commander = None;
    let mut main = None;
    let expected = format!("Install {head}");
    for q in questions {
        let direct = q["thread"] == task;
        let related = direct || rows(q, "affects")?.contains(&target);
        let superseded = !q["superseded_by"].is_null();
        let for_commander = q["respondent"] == "commander";
        pending |= generated::blocks_landing(
            related,
            superseded,
            q["answer"].is_null(),
            q["current"] == true,
            q["state"] == "mending",
        );
        let same = direct && q["basis"]["task"]["report"] == report["id"];
        // Only the commander settles a commander question: a withdrawal by anyone else or a
        // replacement by another kind of question leaves it in force on this report.
        let settled = q["withdrawal"]["actor"] == "commander"
            || questions
                .iter()
                .any(|n| n["id"] == q["superseded_by"] && n["respondent"] == "commander");
        unsettled |= generated::commander_unsettled(
            for_commander,
            related,
            !q["answer"].is_null(),
            settled,
            same,
            q["current"] == true || q["state"] == "mending",
        );
        let offered = if direct { install_option(q)? } else { None };
        if let Some(option) = offered {
            held = generated::latest_decision(
                held,
                true,
                false,
                for_commander && !q["answer"].is_null(),
                true,
                commander_chose(view, task, q, option)?,
            );
        }
        let offers = same && offered == Some(expected.as_str());
        let shown = screens::illustrated(screens, q);
        // An open or stale install question still counts as not approved, unless the commander withdrew it.
        commander = generated::latest_decision(
            commander,
            same,
            superseded,
            for_commander && q["withdrawal"]["actor"] != "commander",
            offers,
            shown && commander_chose(view, task, q, &expected)?,
        );
        let asked = comment(&q["id"]);
        let answer = comment(&q["answer"]).filter(|c| {
            q["state"] == "answered" && c["actor"] == q["respondent"] && c["amended"].is_null()
        });
        let quiet = asked.and_then(|a| a["sequence"].as_i64()).is_some_and(|at| {
            !comments.iter().any(|c| {
                c["thread"] == task
                    && c["actor"] == "commander"
                    && c["sequence"].as_i64().is_none_or(|n| n > at)
            })
        });
        let eligible = !for_commander
            && answer.is_some()
            && generated::main_eligible(
                q["actor"] == q["respondent"],
                asked.is_some_and(|c| c["main_at_write"] == true),
                answer.is_some_and(|c| c["main_at_write"] == true),
                q["grounds"].as_str().is_some_and(|g| !g.trim().is_empty()),
                quiet,
            );
        main = generated::latest_decision(
            main,
            same,
            superseded,
            eligible,
            offers,
            shown && answer.is_some_and(|c| c["body"] == expected.as_str()),
        );
    }
    let held = held == Some(false);
    let decision = generated::install_decision(commander, held || unsettled, main);
    let changed = screens::changed(screens).unwrap_or(false);
    Ok(generated::decision_clear(
        pending,
        changed,
        generated::decision_needed(
            changed,
            requested,
            held,
            commander.is_some() || main.is_some(),
        ),
        decision.unwrap_or(false),
    ))
}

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
    let git = pending.parent().ok_or("No hold directory")?;
    if integration.is_some() && screens::missing(git, &pair, screen)? {
        verify(gh, base, None, &red)?;
        receipt(gh, number, head, &pr)?;
        screens::prepare(git, number, &pair)
            .map_err(|e| format!("Screen comparison for {} failed. {e}", pair.merge))?;
        return Ok(json!({"captured":pair.merge}));
    }
    let screens = screens::read(git, &pair, screen)?;
    verify(gh, base, None, &red)?;
    let first_review = receipt(gh, number, head, &pr)?;
    let latest = pull(gh, number, head)?;
    let mergeable = latest["mergeable"] == true;
    let same_base = latest["base"]["sha"] == base;
    let refreshed = same_base
        .then(|| receipt(gh, number, head, &latest))
        .transpose()?;
    let view = state()?;
    let current = report(&view, task)?;
    let clear = decision_for(&view, task, current, &screens, requested, head)?;
    let recorded = rows(current, "evidence")?;
    if let Some(last) = &refreshed {
        let (verdict, detail) = last.verdict(&view, task, field(current, "id")?);
        match verdict.as_str() {
            "pass" => (),
            "blocker" => return Err(Blocker(detail).into()),
            _ if integration.is_some() => return Ok(json!({"review_request":detail})),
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
    if !generated::manual_clear(
        current == original,
        clear,
        same_base,
        mergeable,
        reviewed,
        latest["head"]["sha"] == head,
    ) {
        let evidence = if screens.is_null() {
            String::new()
        } else {
            format!(". See .git/ac-screens/{}/screens.json", pair.merge)
        };
        let reason = format!(
            "Merge held. Report unchanged={}, decision clear={clear}, base verified={same_base}, mergeable={mergeable}, review evidence matches={reviewed}{evidence}",
            current == original
        );
        if integration.is_some() && !clear && current == original && same_base {
            return Ok(
                json!({"ready":false,"head":head,"base":base,"screens":screens,"reason":reason}),
            );
        }
        return Err(reason.into());
    }
    if integration.is_some_and(|i| !i.final_check) {
        return Ok(json!({"ready":true,"head":head,"base":base}));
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
mod tests;
