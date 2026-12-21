//! The ac queue checks reports independently and finalizes one at a time. Other providers share only the install lane.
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
    collections::HashMap,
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
    let spent = format!(
        "보고 {report}의 게이트가 같은 커밋 {commit}에서 다시 실패했습니다: {observed} 자동 재검증은 커밋마다 한 번이라 다시 요청하지 않습니다. 실패를 고친 새 커밋으로 보고하거나, 같은 실패가 되풀이되는 까닭을 메인에게 알려 주세요."
    );
    repair::gate_retry(db, root, actor, &work, text, spent)
}

fn prepare(tx: &Connection) -> Result<()> {
    tx.execute_batch("CREATE TABLE IF NOT EXISTS landing_progress(task TEXT PRIMARY KEY, report TEXT NOT NULL, status TEXT NOT NULL CHECK(status IN ('active','done','retry'))) STRICT;")?;
    // Receipts carried through shipping persist here past the pass that observed them.
    // Older stores already have the table without these columns.
    let _ = tx.execute_batch("ALTER TABLE landing_progress ADD COLUMN review_commit TEXT;");
    let _ = tx.execute_batch("ALTER TABLE landing_progress ADD COLUMN review_receipt TEXT;");
    checks::prepare_turns(tx)?;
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
    let _ = tx.execute_batch("ALTER TABLE landing_rerun ADD COLUMN run TEXT;");
    let _ = tx.execute_batch("ALTER TABLE landing_rerun ADD COLUMN asked INTEGER;");
    tx.execute_batch("CREATE TABLE IF NOT EXISTS landing_conflict_rounds(task TEXT PRIMARY KEY, rounds INTEGER NOT NULL) STRICT;")?;
    tx.execute_batch("CREATE TABLE IF NOT EXISTS landing_review_rounds(task TEXT PRIMARY KEY, rounds INTEGER NOT NULL) STRICT;")?;
    tx.execute_batch("CREATE TABLE IF NOT EXISTS landing_gate_retry(task TEXT NOT NULL, commit_oid TEXT NOT NULL, attempts INTEGER NOT NULL, PRIMARY KEY(task,commit_oid)) STRICT; CREATE TABLE IF NOT EXISTS landing_receipt_retry(task TEXT NOT NULL, commit_oid TEXT NOT NULL, attempts INTEGER NOT NULL, PRIMARY KEY(task,commit_oid)) STRICT;")?;
    Ok(())
}

/// Prefer an active reservation across restarts, including while the install unit runs.
fn tick(
    root: &Path,
    provider: &Path,
    key: &Path,
    hold: &mut Option<String>,
    checked: Option<&super::arrival::ArrivalCheck<'_>>,
) -> Result<Option<Duration>> {
    let token = fs::read_to_string(key)?;
    let actor = credentials::authenticate(root, token.trim())
        .ok_or("Invalid landing supervisor credential")?;
    let handoff = if checked.is_none() {
        super::handoff::pass(root, provider, &actor, &|| {
            crate::workspace::worker::resume::held_saved(root)
        })
    } else {
        Vec::new()
    };
    let mut db = storage::database(&root.join("journal.sqlite3"))?;
    let serial = provider == Path::new("builtin:github") && serial::ac_repo();
    let checkout = serial.then(serial::checkout).transpose()?;
    let targets = {
        let tx = journal::store::begin(&mut db)?;
        if lifecycle::main_session(&tx)?.as_deref() != Some(&actor)
            || checked.is_some_and(|check| check.actor != actor)
        {
            return Err("Landing supervisor credential must be the current main".into());
        }
        if checked.is_some_and(|check| Some(check.checkout) != checkout.as_deref()) {
            return Err("Arrival checkout changed during main check".into());
        }
        prepare(&tx)?;
        let scope = builtin_scope(&tx, provider)?;
        if serial && (scope.as_deref() != Some("ac") || !serial::enabled()) {
            return Err("The ac queue requires the ac slug and managed installation".into());
        }
        let targets = if serial {
            super::admission::lookup_targets(&tx)?
        } else {
            Vec::new()
        };
        tx.commit()?;
        targets
    };
    let mut lookups = HashMap::new();
    if let Some(checkout) = checkout.as_deref() {
        for (report, commit, expected) in targets {
            let lookup =
                super::admission::observe(checkout, &report, Some(&commit), expected.as_deref());
            lookups.insert((report, commit), lookup);
        }
    }
    let tx = journal::store::begin(&mut db)?;
    if lifecycle::main_session(&tx)?.as_deref() != Some(&actor)
        || credentials::authenticate(root, token.trim()).as_deref() != Some(actor.as_str())
        || checked.is_some_and(|check| check.actor != actor)
    {
        return Err("Landing supervisor credential must be the current main".into());
    }
    prepare(&tx)?;
    let scope = builtin_scope(&tx, provider)?;
    if serial && (scope.as_deref() != Some("ac") || !serial::enabled()) {
        return Err("The ac queue requires the ac slug and managed installation".into());
    }
    let recorded_at: String =
        tx.query_row("SELECT strftime('%Y-%m-%dT%H:%M:%fZ','now')", [], |r| {
            r.get(0)
        })?;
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
            let work = Work {
                task: id.into(),
                report: report.into(),
                commit: commit.into(),
            };
            tx.execute_batch("SAVEPOINT reconcile_retry")?;
            let status = match repair::progress(&tx, root, &actor, &work) {
                Ok(status) => status,
                Err(error) => {
                    tx.execute_batch("ROLLBACK TO reconcile_retry; RELEASE reconcile_retry")?;
                    untold.push(format!(
                        "Landing progress for report {report} held. {error}"
                    ));
                    continue;
                }
            };
            tx.execute_batch("RELEASE reconcile_retry")?;
            if status.as_deref() == Some("retry") {
                continue;
            }
            if serial
                && status.is_none()
                && serial::gate_passed(&tx, report)?
                && serial::mode(item).is_some()
            {
                if let Some(lookup) = lookups.get(&(report.to_owned(), commit.to_owned())) {
                    super::admission::record_lookup(&tx, lookup, &recorded_at)?;
                } else if !super::admission::verified(&tx, report, commit)? {
                    continue;
                }
            }
            if serial && status.is_none() && !super::admission::admissible(&tx, item)? {
                if request_gate_retry(&tx, root, &actor, id, report, commit, item)? {
                    untold.push(format!(
                        "Report {report} gate failed; automatic verification retry requested for commit {commit}"
                    ));
                } else if serial::gate_passed(&tx, report)?
                    && serial::mode(item).is_some()
                    && let Some(reason) = super::admission::receipt_reason(&tx, report, commit)?
                {
                    untold.push(repair::receipt_repair_message(
                        &tx, root, &actor, id, report, commit, &reason,
                    )?);
                }
                continue;
            }
            if !pending(status.as_deref()) {
                // Only the ac queue holds a report on the Board; elsewhere the judge's turn never changed.
                if serial
                    && status.as_deref() == Some("done")
                    && let Err(error) = super::notice::installed(&tx, &mains, &actor, &task, &work)
                {
                    untold.push(format!(
                        "Assessment notice for report {report} not recorded. {error}"
                    ));
                }
                continue;
            }
            candidates.push((item["recorded_at"].as_str().unwrap_or("").to_owned(), work));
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
    for (task, report) in olds {
        if seen.contains(&(task.clone(), report.clone())) {
            continue;
        }
        let fenced: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM landing_install_fence WHERE task=?1 AND report=?2)",
            params![task, report],
            |r| r.get(0),
        )?;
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
    pass.reasons.extend(handoff);
    if serial {
        checks::prepare(&tx)?;
        let live_checkout = serial::checkout()?;
        if checkout.as_deref() != Some(live_checkout.as_path())
            || checked.is_some_and(|check| check.checkout != live_checkout)
        {
            return Err("Arrival checkout changed during main check".into());
        }
        let checkout = live_checkout;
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
        let holds =
            checks::select(
                &tx,
                &mut candidates,
                held || installing,
                |work, check| match pass
                    .priority(Some(&tx), root, &actor, work, check)
                    .and_then(|rank| {
                        if !arrival || matches!(rank, checks::Priority::Parked(_)) {
                            return Ok(rank);
                        }
                        if super::super::authority::find(
                            &tx,
                            &actor,
                            Some(&format!("task:{}", work.task)),
                            super::super::generated::Capability::Manage,
                        )?
                        .is_none()
                        {
                            return Err("Arrival requires task management authority".into());
                        }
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
                },
            )?;
        pass.reasons.extend(holds);
        for (work, block) in blockers.into_values() {
            let Some(check) = checked else {
                tx.rollback()?;
                let check = super::arrival::ArrivalCheck {
                    actor: &actor,
                    checkout: &checkout,
                    main: super::arrival::remote_main(&checkout),
                };
                return tick(root, provider, key, hold, Some(&check));
            };
            if let Some(why) = super::arrival::arrival_block_reason(&check.main, &block) {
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
    for (_, work) in candidates {
        let result = step(root, provider, key, &actor, &work, serial, &mut pass);
        if let Err(error) = result {
            if !serial {
                return Err(error);
            }
            pass.reasons
                .push(format!("Queue report {} held. {error}", work.report));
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
