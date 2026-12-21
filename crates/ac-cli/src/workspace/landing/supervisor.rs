//! The ac queue checks up to two integrations at once and finalizes one at a time. Other providers share only the install lane.
use super::repair::freeze;
use super::step::step;
use super::{Result, Work, checks, repair, serial};
use crate::{
    journal, storage,
    workspace::{credentials, lifecycle},
};
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::Value;
use std::{
    fs,
    path::{Path, PathBuf},
    time::Duration,
};

/// Only progress for the current report counts. A repair retires that report too.
pub(in crate::workspace) fn pending(status: Option<&str>) -> bool {
    matches!(status, None | Some("active"))
}

/// Bind the built-in GitHub provider to one registered local repository. Its adapter separately
/// checks the checkout's actual fetch/push origin before performing GitHub writes.
pub(super) fn builtin_scope(db: &Connection, provider: &Path) -> Result<Option<String>> {
    if provider != Path::new("builtin:github") {
        return Ok(None);
    }
    let slug = std::env::var("AC_LANDING_GITHUB_SLUG")
        .map_err(|_| "Set AC_LANDING_GITHUB_SLUG to the registered repository")?;
    let checkout = std::fs::canonicalize(
        std::env::var_os("AC_LANDING_GITHUB_CHECKOUT").ok_or("Set AC_LANDING_GITHUB_CHECKOUT")?,
    )?;
    if super::super::repositories::checkout(&slug).as_deref() != Some(checkout.as_path()) {
        return Err("GitHub checkout must match the configured repository mapping".into());
    }
    let record: Option<String> = db
        .query_row(
            "SELECT document FROM workspace_repositories WHERE slug=?1",
            [&slug],
            |r| r.get(0),
        )
        .optional()?;
    let record: Value =
        serde_json::from_str(&record.ok_or("GitHub repository slug is not registered")?)?;
    if let Some(remote) = record["remote"].as_str() {
        let repo = std::env::var("AC_LANDING_GITHUB_REPO")?;
        let remote = remote.strip_suffix(".git").unwrap_or(remote);
        if remote != format!("https://github.com/{repo}")
            && remote != format!("git@github.com:{repo}")
            && remote != format!("ssh://git@github.com/{repo}")
        {
            return Err("Registered repository remote does not match GitHub provider".into());
        }
    }
    Ok(Some(slug))
}

pub(in crate::workspace) fn task_repository(db: &Connection, task: &Value) -> Result<String> {
    let mission = task["mission"].as_str().ok_or("Task mission missing")?;
    let document: String = db.query_row(
        "SELECT document FROM missions WHERE id=?1",
        [mission],
        |r| r.get(0),
    )?;
    let mission: Value = serde_json::from_str(&document)?;
    let named = |v: &Value| v.as_str().map(str::to_owned);
    Ok(super::super::repositories::generated::repository_of(
        &named(&task["repository"]),
        &named(&mission["repository"]),
    ))
}

fn failed_gate(db: &Connection, report: &str) -> Result<Option<String>> {
    let has_table = db
        .prepare(
            "SELECT name FROM sqlite_master WHERE type='table' AND name='workspace_report_gates'",
        )?
        .exists([])?;
    if !has_table {
        return Ok(None);
    }
    Ok(db
        .query_row(
            "SELECT observation FROM workspace_report_gates WHERE report=?1 AND status='fail'",
            [report],
            |r| r.get::<_, Option<String>>(0),
        )
        .optional()?
        .flatten())
}

pub(super) fn request_gate_retry(
    db: &Connection,
    root: &Path,
    actor: &str,
    task: &str,
    report: &str,
    commit: &str,
    item: &Value,
) -> Result<bool> {
    let Some(observed) = failed_gate(db, report)? else {
        return Ok(false);
    };
    if serial::mode(item).is_none() {
        return Ok(false);
    }
    let work = Work {
        task: task.into(),
        report: report.into(),
        commit: commit.into(),
    };
    let text = format!(
        "보고 {report}의 게이트가 실패했습니다: {observed} 같은 커밋 {commit}에서 전체 검증을 다시 실행하고 통과한 결과를 새 보고로 남겨 주세요. 자동 재검증은 이 커밋에 한 번만 시도합니다."
    );
    repair::gate_retry(db, root, actor, &work, text)
}

fn arrival_block_reason(main: &Result<String>, block: &Value) -> Option<String> {
    match (main, block["base"].as_str()) {
        (Ok(main), Some(base)) if main == base => None,
        (Ok(_), Some(_)) => Some("main moved".to_owned()),
        (Ok(_), None) => Some("Block lacks its base".to_owned()),
        (Err(error), _) => Some(error.to_string()),
    }
}

fn arrival_authority(db: &Connection, actor: &str, work: &Work) -> Result<()> {
    super::super::authority::find(
        db,
        actor,
        Some(&format!("task:{}", work.task)),
        super::super::generated::Capability::Manage,
    )?
    .ok_or("Arrival requires task management authority")?;
    Ok(())
}

struct ArrivalCheck<'a> {
    actor: &'a str,
    checkout: &'a Path,
    main: Result<String>,
}

/// Prefer an active reservation across restarts, including while the install unit runs.
fn tick(
    root: &Path,
    provider: &Path,
    key: &Path,
    hold: &mut Option<String>,
    checked: Option<&ArrivalCheck<'_>>,
) -> Result<Option<Duration>> {
    let token = fs::read_to_string(key)?;
    let actor = credentials::authenticate(root, token.trim())
        .ok_or("Invalid landing supervisor credential")?;
    let mut db = storage::database(&root.join("journal.sqlite3"))?;
    let tx = journal::store::begin(&mut db)?;
    if lifecycle::main_session(&tx)?.as_deref() != Some(&actor)
        || checked.is_some_and(|check| check.actor != actor)
    {
        return Err("Landing supervisor credential must be the current main".into());
    }
    tx.execute_batch("CREATE TABLE IF NOT EXISTS landing_progress(task TEXT PRIMARY KEY, report TEXT NOT NULL, status TEXT NOT NULL CHECK(status IN ('active','done','retry'))) STRICT;")?;
    // Receipts carried through shipping persist here past the pass that observed them.
    // Older stores already have the table without these columns.
    let _ = tx.execute_batch("ALTER TABLE landing_progress ADD COLUMN review_commit TEXT;");
    let _ = tx.execute_batch("ALTER TABLE landing_progress ADD COLUMN review_receipt TEXT;");
    checks::prepare_turns(&tx)?;
    tx.execute_batch("CREATE TABLE IF NOT EXISTS landing_install_fence(task TEXT PRIMARY KEY, report TEXT NOT NULL, merged_commit TEXT NOT NULL) STRICT;
        CREATE TRIGGER IF NOT EXISTS landing_fence_task_update BEFORE UPDATE ON tasks WHEN EXISTS(SELECT 1 FROM landing_install_fence WHERE task=OLD.id) BEGIN SELECT RAISE(ABORT,'Task installation is in flight'); END;
        CREATE TRIGGER IF NOT EXISTS landing_fence_task_delete BEFORE DELETE ON tasks WHEN EXISTS(SELECT 1 FROM landing_install_fence WHERE task=OLD.id) BEGIN SELECT RAISE(ABORT,'Task installation is in flight'); END;
        CREATE TRIGGER IF NOT EXISTS landing_fence_mission_update BEFORE UPDATE ON missions WHEN EXISTS(SELECT 1 FROM tasks JOIN landing_install_fence f ON f.task=tasks.id WHERE tasks.mission=OLD.id) BEGIN SELECT RAISE(ABORT,'Task installation is in flight'); END;
        CREATE TRIGGER IF NOT EXISTS landing_fence_mission_delete BEFORE DELETE ON missions WHEN EXISTS(SELECT 1 FROM tasks JOIN landing_install_fence f ON f.task=tasks.id WHERE tasks.mission=OLD.id) BEGIN SELECT RAISE(ABORT,'Task installation is in flight'); END;
        CREATE TRIGGER IF NOT EXISTS landing_fence_main_update_v2 BEFORE UPDATE ON workspace_commissions WHEN (OLD.role='main' OR OLD.session=(SELECT session FROM workspace_commissions WHERE role='main' AND revoked_at IS NULL)) AND EXISTS(SELECT 1 FROM landing_install_fence) BEGIN SELECT RAISE(ABORT,'Main authority is held while landing is in flight'); END;
        CREATE TRIGGER IF NOT EXISTS landing_fence_main_delete_v2 BEFORE DELETE ON workspace_commissions WHEN (OLD.role='main' OR OLD.session=(SELECT session FROM workspace_commissions WHERE role='main' AND revoked_at IS NULL)) AND EXISTS(SELECT 1 FROM landing_install_fence) BEGIN SELECT RAISE(ABORT,'Main authority is held while landing is in flight'); END;
        CREATE TRIGGER IF NOT EXISTS landing_fence_grant_update BEFORE UPDATE ON workspace_grants WHEN OLD.session=(SELECT session FROM workspace_commissions WHERE role='main' AND revoked_at IS NULL) AND EXISTS(SELECT 1 FROM landing_install_fence) BEGIN SELECT RAISE(ABORT,'Main authority is held while landing is in flight'); END;
        CREATE TRIGGER IF NOT EXISTS landing_fence_grant_delete BEFORE DELETE ON workspace_grants WHEN OLD.session=(SELECT session FROM workspace_commissions WHERE role='main' AND revoked_at IS NULL) AND EXISTS(SELECT 1 FROM landing_install_fence) BEGIN SELECT RAISE(ABORT,'Main authority is held while landing is in flight'); END;")?;
    tx.execute_batch("CREATE TABLE IF NOT EXISTS landing_queue_attempt(task TEXT PRIMARY KEY, report TEXT NOT NULL) STRICT;")?;
    tx.execute_batch("CREATE TABLE IF NOT EXISTS landing_rerun(task TEXT PRIMARY KEY, report TEXT NOT NULL, head TEXT NOT NULL) STRICT;")?;
    tx.execute_batch("CREATE TABLE IF NOT EXISTS landing_conflict_rounds(task TEXT PRIMARY KEY, rounds INTEGER NOT NULL) STRICT;")?;
    tx.execute_batch("CREATE TABLE IF NOT EXISTS landing_review_rounds(task TEXT PRIMARY KEY, rounds INTEGER NOT NULL) STRICT;")?;
    tx.execute_batch("CREATE TABLE IF NOT EXISTS landing_gate_retry(task TEXT NOT NULL, commit_oid TEXT NOT NULL, attempts INTEGER NOT NULL, PRIMARY KEY(task,commit_oid)) STRICT;")?;
    let scope = builtin_scope(&tx, provider)?;
    let serial = provider == Path::new("builtin:github") && serial::ac_repo();
    if serial && (scope.as_deref() != Some("ac") || !serial::enabled()) {
        return Err("The ac queue requires the ac slug and managed installation".into());
    }
    let mains = crate::workspace::lifecycle::Mains::read(&tx)?;
    let mut candidates = Vec::new();
    // A notice that cannot be written never stops the queue; it is reported like a hold.
    let mut untold = Vec::new();
    {
        let mut rows = tx.prepare(
            "SELECT document FROM tasks WHERE json_extract(document,'$.state.phase')='reported'",
        )?;
        for row in rows.query_map([], |r| r.get::<_, String>(0))? {
            let task: Value = serde_json::from_str(&row?)?;
            if scope
                .as_ref()
                .is_some_and(|slug| task_repository(&tx, &task).ok().as_ref() != Some(slug))
            {
                continue;
            }
            let (Some(id), Some(report)) = (task["id"].as_str(), task["latest_report"].as_str())
            else {
                continue;
            };
            let Some(item) = task["reports"].as_array().and_then(|reports| {
                reports
                    .iter()
                    .find(|item| item["id"] == report && item["outcome"] == "delivered")
            }) else {
                continue;
            };
            let Some(commit) = item["commit"].as_str() else {
                continue;
            };
            if serial && !serial::eligible(&tx, item)? {
                if request_gate_retry(&tx, root, &actor, id, report, commit, item)? {
                    untold.push(format!(
                        "Report {report} gate failed; automatic verification retry requested for commit {commit}"
                    ));
                }
                continue;
            }
            let status: Option<String> = tx
                .query_row(
                    "SELECT status FROM landing_progress WHERE task=?1 AND report=?2",
                    [id, report],
                    |r| r.get(0),
                )
                .optional()?;
            if !pending(status.as_deref()) {
                // Only the ac queue holds a report on the Board; elsewhere the judge's turn never changed.
                if serial && status.as_deref() == Some("done") {
                    let work = Work {
                        task: id.into(),
                        report: report.into(),
                        commit: commit.into(),
                    };
                    if let Err(error) = super::notice::installed(&tx, &mains, &actor, &task, &work)
                    {
                        untold.push(format!(
                            "Assessment notice for report {report} not recorded. {error}"
                        ));
                    }
                }
                continue;
            }
            candidates.push((
                item["recorded_at"].as_str().unwrap_or("").to_owned(),
                Work {
                    task: id.into(),
                    report: report.into(),
                    commit: commit.into(),
                },
            ));
        }
    }
    candidates.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.report.cmp(&b.1.report)));
    let seen: Vec<(String, String)> = candidates
        .iter()
        .map(|(_, w)| (w.task.clone(), w.report.clone()))
        .collect();
    let olds: Vec<(String, String)> = {
        let mut out = Vec::new();
        let mut rows =
            tx.prepare("SELECT task,report FROM landing_progress WHERE status='active'")?;
        for row in rows.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))? {
            out.push(row?);
        }
        out
    };
    let mut withdrawn = Vec::new();
    for (task, report) in olds {
        if seen.contains(&(task.clone(), report.clone())) {
            continue;
        }
        let fenced: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM landing_install_fence WHERE task=?1 AND report=?2)",
            params![task, report],
            |r| r.get(0),
        )?;
        if serial && tx.table_exists(None, "landing_checks")? {
            let prior = Work {
                task: task.clone(),
                report: report.clone(),
                commit: String::new(),
            };
            let check = checks::snapshot(&tx, &prior)?;
            if !fenced && checks::unresolved(&check) {
                // Only this lane waits. A newer report of the task must not replace its record.
                candidates.retain(|(_, work)| work.task != task);
                if checks::stale_unresolved(&tx, &prior)? {
                    untold.push(format!(
                        "Reconcile the stale publication of withdrawn report {report}"
                    ));
                } else {
                    withdrawn.push((prior, check["binding"]["head"].clone()));
                }
                continue;
            }
        }
        if fenced || (!serial && root.join("landing-install.json").exists()) {
            tx.commit()?;
            return Err(
                "Stale report has an uncertain installation; reconcile its unit before continuing"
                    .into(),
            );
        }
        tx.execute(
            "DELETE FROM landing_progress WHERE task=?1 AND report=?2 AND status='active'",
            params![task, report],
        )?;
    }
    let mut pass = checks::Pass::default();
    pass.reasons.extend(untold);
    if serial {
        checks::prepare(&tx)?;
        let checkout = serial::checkout()?;
        if checked.is_some_and(|check| check.checkout != checkout) {
            return Err("Arrival checkout changed during main check".into());
        }
        let held = checkout.join(super::manual::PENDING).try_exists()?;
        let installing = root.join("landing-install.json").try_exists()?;
        checks::recover(&tx, &candidates, held, installing)?;
        // An unreadable saved check is held by selection; for the bound it counts as awaiting.
        pass.survey(
            candidates
                .iter()
                .map(|(_, work)| {
                    let check = checks::snapshot(&tx, work)
                        .unwrap_or_else(|_| serde_json::json!({"ready": false}));
                    (work.clone(), check)
                })
                .collect(),
        );
        let arrival = super::arrival::required(root)?;
        let main = super::notice::Main::new();
        let mut blockers = std::collections::BTreeMap::new();
        let waiting = candidates.clone();
        let mut visited = std::collections::BTreeSet::new();
        let holds = checks::select(
            &tx,
            &mut candidates,
            held || installing,
            serial::single_lane()?,
            |work, check| {
                visited.insert(work.report.clone());
                match pass
                    .priority(Some(&tx), root, &actor, work, check)
                    .and_then(|rank| {
                        if !arrival || matches!(rank, checks::Priority::Parked(_)) {
                            return Ok(rank);
                        }
                        arrival_authority(&tx, &actor, work)?;
                        if let Some(block) = super::arrival::stage(
                            &tx,
                            root,
                            &checkout,
                            work,
                            super::notice::fetched(&main).ok(),
                        )? {
                            blockers.insert(work.report.clone(), (work.clone(), block));
                            return Ok(checks::Priority::Parked(None));
                        }
                        Ok(rank)
                    }) {
                    Ok(rank) => rank,
                    Err(error) => {
                        pass.reasons
                            .push(format!("Queue report {} held. {error}", work.report));
                        checks::Priority::Parked(None)
                    }
                }
            },
        )?;
        pass.reasons.extend(holds);
        for (_, work) in waiting.iter().filter(|(_, work)| {
            arrival
                && !visited.contains(&work.report)
                && !candidates
                    .iter()
                    .any(|(_, owner)| owner.report == work.report)
        }) {
            let next = arrival_authority(&tx, &actor, work).and_then(|()| {
                let check = checks::snapshot(&tx, work)?;
                if check["publishing"] == true {
                    // Another lane pauses for this merge. Retiring it here would lose its effects.
                    return Ok(None);
                }
                let rank = pass.priority(None, root, &actor, work, &check)?;
                if matches!(rank, checks::Priority::Parked(_)) {
                    return Ok(None);
                }
                let base = super::notice::fetched(&main).ok();
                super::arrival::off_lane(&tx, root, &checkout, work, base)
            });
            match next {
                Ok(Some(block)) => {
                    blockers.insert(work.report.clone(), (work.clone(), block));
                }
                Ok(None) => (),
                Err(error) => pass
                    .reasons
                    .push(format!("Queue report {} held. {error}", work.report)),
            }
        }
        for (work, block) in blockers.into_values() {
            let Some(check) = checked else {
                tx.rollback()?;
                let check = ArrivalCheck {
                    actor: &actor,
                    checkout: &checkout,
                    main: super::arrival::remote_main(&checkout),
                };
                return tick(root, provider, key, hold, Some(&check));
            };
            if let Some(why) = arrival_block_reason(&check.main, &block) {
                pass.reasons.push(format!(
                    "Queue report {} waits. Arrival block is not current. {why}",
                    work.report
                ));
                continue;
            }
            repair::review_comment(&tx, root, &actor, &work, &block)?;
            super::step::retry(&tx, root, &actor, &work, &block)?;
        }
    }
    tx.commit()?;
    for (work, head) in withdrawn {
        let stopped = head
            .as_str()
            .ok_or_else(|| "Missing publication binding".into())
            .and_then(serial::withdraw);
        if let Err(error) = stopped {
            pass.reasons
                .push(format!("Withdrawn report {} held. {error}", work.report));
            continue;
        }
        db.execute(
            "DELETE FROM landing_progress WHERE task=?1 AND report=?2 AND status='active'",
            params![work.task, work.report],
        )?;
        pass.rescan = true;
    }
    for (_, work) in candidates {
        let result = step(root, provider, key, &actor, &work, serial, &mut pass);
        if let Err(error) = result {
            if !serial {
                return Err(error);
            }
            pass.reasons
                .push(format!("Queue report {} held. {error}", work.report));
        }
        // One lane's merge or installation stops the others until it is known to be over.
        if serial && super::step::merging(root) {
            break;
        }
    }
    if serial {
        pass.reasons.extend(super::retire::sweep(root, &seen));
    }
    if !pass.reasons.is_empty() {
        *hold = Some(pass.reasons.join("\n"));
    }
    if serial {
        return Ok(Some(if pass.rescan {
            Duration::ZERO
        } else {
            Duration::from_secs(5)
        }));
    }
    // The red-main reading is board state, not report state: refresh it every
    // controller cycle even when no report is waiting (comment-landing-legacy-freeze).
    if provider == Path::new("builtin:github") {
        let mut db = storage::database(&root.join("journal.sqlite3"))?;
        let tx = journal::store::begin(&mut db)?;
        if lifecycle::main_session(&tx)?.as_deref() == Some(&actor)
            && credentials::authenticate(root, fs::read_to_string(key)?.trim()).as_deref()
                == Some(&actor)
            && let Ok(observed) = super::observe_main(root, provider)
        {
            freeze(&tx, root, &actor, &observed)?;
        }
        tx.commit()?;
    }
    Ok(Some(Duration::from_secs(2)))
}

pub fn configured(root: &Path, last_hold: &mut Option<String>) -> Result<Option<Duration>> {
    let Some(provider) = std::env::var_os("AC_LANDING_PROVIDER").map(PathBuf::from) else {
        return Ok(Some(Duration::MAX));
    };
    let key = std::env::var_os("AC_LANDING_KEY")
        .map(PathBuf::from)
        .ok_or("Set AC_LANDING_KEY to the current main credential")?;
    // Cover selection through cleanup, including the gap between SQLite and the Git hold.
    let _lock = (provider == Path::new("builtin:github") && serial::ac_repo())
        .then(|| super::lock(root))
        .transpose()?;
    let mut hold = None;
    let result = tick(root, &provider, &key, &mut hold, None);
    if hold != *last_hold {
        if let Some(reason) = &hold {
            eprintln!("{reason}");
        }
        *last_hold = hold;
    }
    result
}

#[cfg(test)]
#[path = "supervisor_tests.rs"]
mod tests;
