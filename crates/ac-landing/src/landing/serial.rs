use super::{
    Application, Result, Work,
    checkout::{self, PENDING, ancestor, clean, ensure_commit, fetch, integrate},
    external,
    generated::{self, Action},
    github::GitHub,
    github_publish::{self, REPO, identity, ours},
    installer::{self, reserved},
    manual::{self, Integration},
    queue::asks_main,
};
use crate::{slots::line, storage};
use serde_json::{Value, json};
use std::{env, fs, path::Path};

fn read(path: &Path) -> Result<Value> {
    Ok(serde_json::from_slice(&fs::read(path)?)?)
}

fn publish(
    app: Application,
    repo: &Path,
    gh: &GitHub,
    actor: &str,
    token: &str,
    work: &Work,
    check: &Value,
) -> Result<Value> {
    let root = app.root;
    let pending = repo.join(PENDING);
    if reserved(root).try_exists()? || pending.with_extension("red").try_exists()? {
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
    clean(repo)?;
    let fetched = fetch(repo)?;
    let (base, moved) = super::stale::bound(repo, &check["binding"], &fetched)?;
    ensure_commit(repo, &work.commit)?;
    let Some((head, tree)) = integrate(repo, &base, &work.commit)? else {
        return Ok(json!({"conflict":true,"base":base}));
    };
    let arrival = super::arrival::required(root)?;
    if arrival && let Some(stop) = super::arrival::guard(root, work, &base, &head)? {
        return Ok(stop);
    }
    let (confirmed, attempt) =
        super::checks::bind_authorized(root, actor, token, work, &base, &head)?;
    let identity = identity(&work.report, &base);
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
    if pr["state"] == "open" && (moved || pr["base"]["sha"] == base) {
        let db = storage::database(&root.join("journal.sqlite3"))?;
        super::checks::confirm(&db, work, &base, &head, (!moved).then_some(attempt))?;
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
    let requested = asks_main(current);
    let candidate = Integration {
        work,
        head: &head,
        base: &base,
        tree: &tree,
        resumed: check["resumed"] == true,
        stage: app.stage,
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
        Err(error) if error.is::<external::Blocker>() => {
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
    let fenced = super::block::fenced(&db, work)?.ok_or("Queue lost its installation fence")?;
    if fenced == work.commit {
        return Ok(json!({"merged_commit":sha}));
    }
    if fenced != sha || ancestor(repo, sha, &fetch(repo)?) != Some(true) {
        return Err("Queue needs the reserved merge on main".into());
    }
    let reservation = reserved(root);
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
    let view = super::evidence::decision_view(root, actor)?;
    let report = manual::report(&view, &work.task)?;
    if report["id"] != work.report {
        return Err("Installation report changed".into());
    }
    let (verdict, detail) = receipt.merged_verdict(&view, &hold);
    if verdict == "unknown" {
        return Ok(json!({"review_request":detail,"hold_reason":detail}));
    }
    if verdict != "pass" {
        return Err(format!("Installation review held. {detail}").into());
    }
    if !manual::installation(
        &view,
        &work.task,
        report,
        &hold["screens"],
        asks_main(report),
        head,
    )?
    .clear
    {
        return Err("Installation decision no longer clear".into());
    }
    let running = installer::holding(root, repo, sha);
    Ok(
        json!({"merged_commit":sha,"fenced":true,"installed":running.is_some(),"running":running,
        "hold":hold,"receipt":receipt.evidence}),
    )
}

fn install(root: &Path, repo: &Path, work: &Work, sha: &str, receipt: &Value) -> Result<()> {
    clean(repo)?;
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
        receipt,
    )
}

fn note_ci(facts: &mut Value, error: &(dyn std::error::Error + 'static)) {
    if let Some(ci) = manual::ci_facts(error)
        && let Some(rows) = ci.as_object()
    {
        for (key, value) in rows {
            facts[key] = value.clone();
        }
    }
    if external::review_pending(error) {
        facts["flight"] = json!(true);
    }
}

pub(super) fn advance(
    app: Application,
    actor: &str,
    token: &str,
    work: &Work,
    check: &Value,
    rerun: Option<(Option<&str>, u64)>,
) -> Result<Value> {
    let root = app.root;
    let repo = checkout::primary()?;
    let gh = ours();
    github_publish::verify_remote(Path::new("git"), &repo, REPO)?;
    ensure_commit(&repo, &work.commit)?;
    let pending = repo.join(PENDING);
    let observe = |result: Result<Value>| match result {
        Ok(value) => value,
        Err(error) => {
            let mut facts = if error.is::<external::Blocker>() {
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
                facts = observe(publish(app, &repo, &gh, actor, token, work, check));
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
    let launched = reserved(root);
    let launched = launched.try_exists()?.then_some(launched);
    for path in launched
        .into_iter()
        .chain([checkout::primary()?.join(PENDING)])
    {
        if read(&path)?["report"] != work.report {
            return Err("Unexpected landing hold after completion".into());
        }
        fs::remove_file(&path)?;
        fs::File::open(path.parent().ok_or("Missing hold directory")?)?.sync_all()?;
    }
    Ok(())
}
