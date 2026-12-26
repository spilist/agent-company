use super::{
    Result, Work,
    generated::{self, Action},
    github::GitHub,
    github_publish, installer,
    manual::{self, Integration, PENDING, REPO},
    oid,
};
use crate::{slots::line, storage};
use rusqlite::{Connection, params};
use serde_json::{Value, json};
use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};

pub(in crate::workspace) fn enabled() -> bool {
    env::var("AC_LANDING_GITHUB_REPO").is_ok_and(|s| s.eq_ignore_ascii_case(REPO))
        && env::var("AC_LANDING_PROVIDER").as_deref() == Ok("builtin:github")
        && env::var("AC_LANDING_GITHUB_SLUG").as_deref() == Ok("ac")
        && env::var("AC_LANDING_MANAGED_INSTALL").as_deref() == Ok("1")
}

pub(super) fn mode(report: &Value) -> Option<String> {
    queue_mode(
        report["evidence"]
            .as_array()?
            .iter()
            .map(|r| (r["reference"].as_str(), r["observation"].as_str())),
    )
}

pub(in crate::workspace) fn queue_mode<'a>(
    evidence: impl Iterator<Item = (Option<&'a str>, Option<&'a str>)>,
) -> Option<String> {
    let mut rows = evidence.filter(|r| r.0 == Some("ac:queue"));
    let mode = rows.next()?.1?;
    rows.next().is_none().then(|| mode.to_owned())
}

pub(super) fn eligible(db: &Connection, report: &Value) -> Result<bool> {
    let mode = mode(report);
    if mode.is_none() {
        return Ok(false);
    }
    let passed = gate_passed(db, report["id"].as_str().ok_or("Missing report")?)?;
    Ok(generated::serial_entry(passed, mode.is_some(), &mode))
}

pub(in crate::workspace) fn gate_passed(db: &Connection, report: &str) -> Result<bool> {
    Ok(db.query_row(
        "SELECT EXISTS(SELECT 1 FROM workspace_report_gates WHERE report=?1 AND status='pass')",
        [report],
        |r| r.get(0),
    )?)
}

pub(super) fn checkout() -> Result<PathBuf> {
    let repo = PathBuf::from(env::var("AC_LANDING_GITHUB_CHECKOUT")?).canonicalize()?;
    if !repo.join(".git").is_dir() {
        return Err("The automatic queue requires the primary checkout".into());
    }
    Ok(repo)
}

fn read(path: &Path) -> Result<Value> {
    Ok(serde_json::from_slice(&fs::read(path)?)?)
}

pub(super) fn fetch_ref(repo: &Path, reference: &str) -> Result<()> {
    let mut command = Command::new("git");
    command
        .current_dir(repo)
        .env("GIT_TERMINAL_PROMPT", "0")
        .args(["fetch", "--no-tags", "origin", reference]);
    super::bounded_for(command, &[], std::time::Duration::from_secs(60))?;
    Ok(())
}

pub(super) fn fetch(repo: &Path) -> Result<String> {
    fetch_ref(repo, "refs/heads/main:refs/remotes/origin/main")?;
    line(repo, &["rev-parse", "--verify", "refs/remotes/origin/main"])
}

pub(in crate::workspace) fn integrate(
    repo: &Path,
    base: &str,
    commit: &str,
) -> Result<Option<(String, String)>> {
    if !oid(base) || !oid(commit) || line(repo, &["cat-file", "-t", commit])? != "commit" {
        return Err("Invalid queue input".into());
    }
    let output = Command::new("git")
        .current_dir(repo)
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
    let mut command = Command::new("git");
    command.current_dir(repo);
    for role in ["AUTHOR", "COMMITTER"] {
        command
            .env(format!("GIT_{role}_NAME"), "Workspace worker")
            .env(
                format!("GIT_{role}_EMAIL"),
                concat!("worker@", "users.noreply.github.com"),
            )
            .env(format!("GIT_{role}_DATE"), &date);
    }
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
    let head = String::from_utf8(super::bounded(command, &[])?)?
        .trim()
        .to_owned();
    if !oid(&head)
        || line(repo, &["show", "-s", "--format=%P %T", &head])?
            != format!("{base} {commit} {tree}")
    {
        return Err("Unexpected integration identity".into());
    }
    Ok(Some((head, tree)))
}

fn publish(
    root: &Path,
    repo: &Path,
    gh: &GitHub,
    actor: &str,
    token: &str,
    work: &Work,
    check: &Value,
) -> Result<Value> {
    let pending = repo.join(PENDING);
    if root.join("landing-install.json").try_exists()?
        || pending.with_extension("red").try_exists()?
    {
        return Err("Resolve existing installation or red main before publication".into());
    }
    if pending.try_exists()? {
        // A merge request is in flight on this base. Publication must wait, not race it.
        return Ok(json!({"queue":true,
            "hold_reason":"Landing held. Inspect .git/ac-landing-pending and run ac worker merged"}));
    }
    if check["claim_version"] != 1 || check["publishing"] != true {
        return Err("Unbound legacy publication needs reconciliation".into());
    }
    super::share::clean(repo)?;
    let fetched = fetch(repo)?;
    let (base, moved) = super::stale::bound(repo, &check["binding"], &fetched)?;
    super::share::ensure_commit(repo, &work.commit)?;
    let Some((head, tree)) = integrate(repo, &base, &work.commit)? else {
        return Ok(json!({"conflict":true,"base":base}));
    };
    let arrival = super::arrival::required(root)?;
    if arrival && let Some(stop) = super::arrival::guard(root, work, &base, &head)? {
        return Ok(stop);
    }
    let confirmed = super::checks::bind_authorized(root, actor, token, work, &base, &head)?;
    let identity = storage::digest(format!("{}:{base}", work.report).as_bytes());
    let mut superseded = false;
    let published = if confirmed {
        github_publish::lookup(REPO, &identity, &head, repo, gh.executable)
    } else {
        github_publish::publish_checked(gh, &identity, &head, repo, Path::new("git"), root, || {
            if (arrival || moved) && super::stale::superseded(repo, &base, &fetch(repo)?)? {
                superseded = true;
                return Err(
                    "Main changed after arrival review. Recheck the new integration".into(),
                );
            }
            Ok(())
        })
    };
    let observed = json!({"base":base,"head":head});
    let pr = match published {
        Ok(Some(pr)) => pr,
        Ok(None) if confirmed => return Ok(super::stale::unlisted(&work.report, &base)),
        Ok(None) => return Ok(json!({"flight":true})),
        Err(error) if superseded => {
            return Ok(json!({"terminal_hold":true,"observed_publication":observed,
                "hold_reason":error.to_string()}));
        }
        Err(error) if error.is::<github_publish::ClosedUnmerged>() => {
            return super::stale::closed(gh, work, (&base, &head), &*error);
        }
        Err(error) if error.is::<github_publish::PublicationUncertain>() => {
            return Ok(json!({"flight":true,
                "hold_reason":format!("Queue report {} held. {error}", work.report)}));
        }
        Err(error) => return Err(error),
    };
    let number = pr["number"].as_u64().ok_or("Missing integration PR")?;
    if moved && pr["state"] != "open" {
        return Err(format!("Superseded PR #{number} on {base} is not open. Reconcile it").into());
    }
    if !confirmed && pr["state"] == "open" && (moved || pr["base"]["sha"] == base) {
        let db = storage::database(&root.join("journal.sqlite3"))?;
        super::checks::confirm(&db, work, &base, &head)?;
    }
    let state = || {
        let mut db = storage::read_database(&root.join("journal.sqlite3"))?;
        let tx = db.transaction()?;
        if !super::checks::authorized(&tx, root, actor, token, work)? {
            return Err("Lost publication authority during verification".into());
        }
        super::evidence::in_transaction(&tx, root, actor)
    };
    let view = state()?;
    if moved {
        return super::stale::yielded(gh, work, number, &view, observed);
    }
    let current = manual::report(&view, &work.task)?;
    let requested = mode(current).as_deref() == Some("decision");
    let candidate = Integration {
        work,
        head: &head,
        base: &base,
        tree: &tree,
        resumed: check["resumed"] == true,
        final_check: check["ready"] == true && check["head"] == head && check["base"] == base,
    };
    let label = format!("PR #{number} integration {head} on {base}");
    let mut initial = Some(view);
    let result = manual::submit(
        gh,
        &pending,
        &work.task,
        number,
        requested,
        manual::Source::Queue(&candidate),
        || initial.take().map_or_else(state, Ok),
    );
    let mut facts = match result {
        Err(error) if error.is::<manual::Blocker>() => {
            super::stale::blocked(gh, work, (&base, &head), format!("{label}. {error}"))?
        }
        Err(error) => {
            let mut facts = json!({"review_detail":label,
                "hold_reason":format!("Queue {label} held. {error}")});
            note_ci(&mut facts, &*error);
            facts
        }
        Ok(progress) if progress["ci"] == "pending" => progress,
        Ok(progress) if progress["terminal_hold"].is_string() => json!({
            "terminal_hold":true, "review_detail":label,
            "hold_reason":format!("Queue {label} held. {}", progress["terminal_hold"].as_str().unwrap())
        }),
        Ok(progress) if progress["review_wait"] == true => json!({
            "review_detail":label, "review_request":progress["review_request"], "check":progress
        }),
        Ok(progress) if progress["review_request"].is_string() => json!({
            "flight":true, "review_request": progress["review_request"], "hold_reason":progress["review_request"]
        }),
        Ok(progress) if progress["ready"].is_boolean() => json!({
            "review_detail":label, "check":progress,
            "hold_reason":progress["reason"].as_str().map(|reason| format!("Queue {label} held. {reason}"))
        }),
        Ok(progress) if progress["captured"].is_string() => {
            json!({"review_detail":label, "captured":progress["captured"]})
        }
        Ok(merged) => json!({"review":"pass",
            "review_detail":format!("{label}. Merged {}. Waiting for Verify push.", merged["merged"])}),
    };
    facts["observed_publication"] = observed;
    Ok(facts)
}

fn proof(root: &Path, repo: &Path, gh: &GitHub, actor: &str, work: &Work) -> Result<Value> {
    let pending = repo.join(PENDING);
    let hold = read(&pending)?;
    if hold["task"] != work.task || hold["report"] != work.report || hold["reported"] != work.commit
    {
        return Err("Another landing owns the hold".into());
    }
    super::screens::validate_reserved(&repo.join(".git"), &hold["screens"])?;
    let checked = manual::check_merged(gh, &pending)?;
    let sha = checked["merged"].as_str().ok_or("No confirmed merge")?;
    let db = storage::read_database(&root.join("journal.sqlite3"))?;
    let fenced: String = db.query_row(
        "SELECT merged_commit FROM landing_install_fence WHERE task=?1 AND report=?2",
        params![work.task, work.report],
        |r| r.get(0),
    )?;
    if fenced == work.commit {
        return Ok(json!({"merged_commit":sha}));
    }
    if fenced != sha || super::retire::ancestor(repo, sha, &fetch(repo)?) != Some(true) {
        return Err("Queue needs the reserved merge on main".into());
    }
    let reservation = root.join("landing-install.json");
    if reservation.try_exists()? {
        let record = read(&reservation)?;
        if record["report"] != work.report
            || record["commit"] != sha
            || record["checkout"].as_str().map(Path::new) != Some(repo)
        {
            return Err("Another installation owns the reservation".into());
        }
        let ctl = env::var_os("AC_LANDING_SYSTEMCTL").unwrap_or_else(|| "systemctl".into());
        let status = installer::supervise(root, Path::new(&ctl))?;
        let notices = installer::notices(root, work, sha, &status)?;
        if status["status"] == "installed" {
            // Older launch records used the original merge receipt exclusively.
            let review = record.get("review").unwrap_or(&hold["review"]);
            return Ok(
                json!({"merged_commit":sha,"fenced":true,"installed":true,"hold":hold,
                "receipt":review,"install_notices":notices}),
            );
        }
        return Ok(installer::waiting(&work.report, sha, &status, notices));
    }
    let head = hold["head"].as_str().ok_or("Missing integration head")?;
    let receipt = super::absence::collect(
        gh,
        pending.parent().ok_or("Missing hold directory")?,
        work,
        hold["pr"].as_u64().ok_or("Missing reserved PR")?,
        head,
        hold["base"].as_str().ok_or("Missing reserved base")?,
    )?;
    let mut view = super::evidence::decision_view(root, actor)?;
    // The merge already found main silent for this review. A later post by main must not
    // stall what is merged; an explicit decision by main still counts.
    if receipt.matches(&hold["review"]) {
        view["main_quiet_ms"] = json!(u64::MAX);
    }
    let report = manual::report(&view, &work.task)?;
    if report["id"] != work.report {
        return Err("Installation report changed".into());
    }
    let (verdict, detail) = receipt.verdict(&view, &work.task, &work.report);
    if verdict == "unknown" {
        return Ok(json!({"review_request":detail,"hold_reason":detail}));
    }
    if verdict != "pass" {
        return Err(format!("Installation review held. {detail}").into());
    }
    if !manual::decision_for(
        &view,
        &work.task,
        report,
        &hold["screens"],
        mode(report).as_deref() == Some("decision"),
        head,
    )? {
        return Err("Installation decision no longer clear".into());
    }
    let running = installer::holding(root, repo, sha);
    Ok(
        json!({"merged_commit":sha,"fenced":true,"installed":running.is_some(),"running":running,
        "hold":hold,"receipt":receipt.evidence}),
    )
}

fn install(root: &Path, repo: &Path, work: &Work, sha: &str, receipt: &Value) -> Result<()> {
    super::share::clean(repo)?;
    line(repo, &["merge", "--ff-only", sha])?;
    if line(repo, &["rev-parse", "HEAD"])? != sha {
        return Err("Primary main differs from verified merge".into());
    }
    let runner = env::var_os("AC_LANDING_SYSTEMD_RUN").unwrap_or_else(|| "systemd-run".into());
    installer::launch_reviewed(
        root,
        &work.report,
        repo,
        sha,
        &env::current_exe()?,
        Path::new(&runner),
        Some(receipt),
    )?;
    Ok(())
}

fn note_ci(facts: &mut Value, error: &(dyn std::error::Error + 'static)) {
    if let Some(ci) = manual::ci_facts(error)
        && let Some(rows) = ci.as_object()
    {
        for (key, value) in rows {
            facts[key] = value.clone();
        }
    }
    if manual::review_pending(error) {
        facts["flight"] = json!(true);
    }
}

pub(super) fn advance(
    root: &Path,
    actor: &str,
    token: &str,
    work: &Work,
    check: &Value,
    rerun: Option<(Option<&str>, u64)>,
) -> Result<Value> {
    let repo = checkout()?;
    let gh = GitHub {
        repository: REPO,
        executable: Path::new("gh"),
    };
    github_publish::verify_remote(Path::new("git"), &repo, REPO)?;
    super::share::ensure_commit(&repo, &work.commit)?;
    let pending = repo.join(PENDING);
    let observe = |result: Result<Value>| match result {
        Ok(value) => value,
        Err(error) => {
            let mut facts = if error.is::<manual::Blocker>() {
                json!({"review":"blocker","review_detail":error.to_string()})
            } else {
                json!({})
            };
            note_ci(&mut facts, &*error);
            facts["hold_reason"] = json!(format!("Queue report {} held. {error}", work.report));
            facts
        }
    };
    let mut held = pending.try_exists()?;
    let mut facts = if held {
        observe(proof(root, &repo, &gh, actor, work))
    } else {
        Value::Null
    };
    loop {
        let merged = facts["merged_commit"].as_str();
        let (failed, why) = super::rerun::failure(rerun, &facts);
        let action = generated::serial_action(
            held,
            merged.is_some(),
            facts["installed"] == true,
            facts["conflict"] == true,
            facts["review"] == "blocker",
            !facts.is_null(),
            failed,
        );
        match action {
            Action::Open => {
                facts = observe(publish(root, &repo, &gh, actor, token, work, check));
                facts = super::rerun::owned(rerun, work, facts);
                held = pending.try_exists()?;
            }
            Action::Wait | Action::Retry | Action::Rerun => {
                if action == Action::Retry && failed == generated::Failure::Spent {
                    facts["rerun"] = json!(why);
                }
                facts["queue"] = json!(held);
                facts["action"] = json!(action);
                return Ok(facts);
            }
            Action::Install if facts["fenced"] != true => {
                return Ok(json!({"action":"fence_install","merged_commit":merged}));
            }
            Action::Install => {
                install(
                    root,
                    &repo,
                    work,
                    merged.ok_or("Missing verified merge")?,
                    &facts["receipt"],
                )?;
                return Ok(json!({"action":action,"merged":true}));
            }
            Action::Done => {
                let sha = merged.ok_or("Missing installed merge")?;
                let hold = &facts["hold"];
                let receipt = &facts["receipt"];
                return Ok(
                    json!({"action":action,"review":"pass","review_commit":hold["head"],"review_receipt":receipt.to_string(),
                    "review_detail":format!("{}. {} {}. {}",installer::outcome(sha, facts["running"].as_str()),receipt["reference"],receipt["observation"],super::screens::summary(&hold["screens"])),
                    "install_notices":facts["install_notices"]}),
                );
            }
        }
    }
}

pub(super) fn cleanup(root: &Path, work: &Work) -> Result<()> {
    let launched = root.join("landing-install.json");
    let launched = launched.try_exists()?.then_some(launched);
    for path in launched.into_iter().chain([checkout()?.join(PENDING)]) {
        if read(&path)?["report"] != work.report {
            return Err("Unexpected landing hold after completion".into());
        }
        fs::remove_file(&path)?;
        fs::File::open(path.parent().ok_or("Missing hold directory")?)?.sync_all()?;
    }
    Ok(())
}

#[cfg(test)]
#[path = "serial_tests.rs"]
mod tests;
