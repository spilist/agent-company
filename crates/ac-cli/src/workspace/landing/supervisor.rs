//! The ac queue checks reports independently and finalizes one at a time. Other providers share only the install lane.
use super::repair::{bump, comment, freeze, retry_body, review_comment, rounds};
use super::{Result, Work, checks, serial};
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

/// Prefer an active reservation across restarts, including while the install unit runs.
fn tick(
    root: &Path,
    provider: &Path,
    key: &Path,
    hold: &mut Option<String>,
) -> Result<Option<Duration>> {
    let token = fs::read_to_string(key)?;
    let actor = credentials::authenticate(root, token.trim())
        .ok_or("Invalid landing supervisor credential")?;
    let mut db = storage::database(&root.join("journal.sqlite3"))?;
    let tx = journal::store::begin(&mut db)?;
    if lifecycle::main_session(&tx)?.as_deref() != Some(&actor) {
        return Err("Landing supervisor credential must be the current main".into());
    }
    tx.execute_batch("CREATE TABLE IF NOT EXISTS landing_progress(task TEXT PRIMARY KEY, report TEXT NOT NULL, status TEXT NOT NULL CHECK(status IN ('active','done','retry'))) STRICT;")?;
    // Receipts carried through shipping persist here past the pass that observed them.
    // Older stores already have the table without these columns.
    let _ = tx.execute_batch("ALTER TABLE landing_progress ADD COLUMN review_commit TEXT;");
    let _ = tx.execute_batch("ALTER TABLE landing_progress ADD COLUMN review_receipt TEXT;");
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
    let scope = builtin_scope(&tx, provider)?;
    let serial = provider == Path::new("builtin:github") && serial::ac_repo();
    if serial && (scope.as_deref() != Some("ac") || !serial::enabled()) {
        return Err("The ac queue requires the ac slug and managed installation".into());
    }
    let mut candidates = Vec::new();
    {
        let mut rows = tx.prepare("SELECT document FROM tasks")?;
        for row in rows.query_map([], |r| r.get::<_, String>(0))? {
            let task: Value = serde_json::from_str(&row?)?;
            if scope
                .as_ref()
                .is_some_and(|slug| task_repository(&tx, &task).ok().as_ref() != Some(slug))
            {
                continue;
            }
            if task["state"]["phase"] != "reported" {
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
                continue;
            }
            let status: Option<(String, String)> = tx
                .query_row(
                    "SELECT report,status FROM landing_progress WHERE task=?1",
                    [id],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()?;
            if status
                .as_ref()
                .is_some_and(|(last, state)| last == report && state != "active")
            {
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
    if serial {
        checks::prepare(&tx)?;
        checks::recover(
            &tx,
            &candidates,
            serial::checkout()?
                .join(super::manual::PENDING)
                .try_exists()?,
            root.join("landing-install.json").try_exists()?,
        )?;
        checks::select(&tx, &mut candidates)?;
    }
    tx.commit()?;
    let mut pass = checks::Pass::default();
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
    if !pass.reasons.is_empty() {
        *hold = Some(pass.reasons.join("\n"));
    }
    if serial {
        return Ok(Some(Duration::from_secs(5)));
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

fn step(
    root: &Path,
    provider: &Path,
    key: &Path,
    actor: &str,
    work: &Work,
    serial: bool,
    pass: &mut checks::Pass,
) -> Result<()> {
    let mut db = storage::database(&root.join("journal.sqlite3"))?;
    {
        let tx = journal::store::begin(&mut db)?;
        tx.execute("INSERT INTO landing_progress(task,report,status) VALUES(?1,?2,'active') ON CONFLICT(task) DO UPDATE SET report=excluded.report,status='active'", params![work.task, work.report])?;
        tx.commit()?;
    }
    let mut observed = if serial {
        Value::Null
    } else {
        super::observe(root, provider, work)?
    };
    let tx = journal::store::begin(&mut db)?;
    let current: Option<String> = tx
        .query_row(
            "SELECT document FROM tasks WHERE id=?1",
            [&work.task],
            |r| r.get(0),
        )
        .optional()?;
    let valid = current
        .as_deref()
        .and_then(|doc| serde_json::from_str::<Value>(doc).ok())
        .is_some_and(|t| {
            t["state"]["phase"] == "reported"
                && t["latest_report"] == work.report
                && t["reports"].as_array().is_some_and(|rs| {
                    rs.iter().any(|r| {
                        r["id"] == work.report
                            && r["commit"] == work.commit
                            && r["outcome"] == "delivered"
                    })
                })
        });
    let scope = builtin_scope(&tx, provider)?;
    if scope.as_ref().is_some_and(|slug| {
        current
            .as_deref()
            .and_then(|doc| serde_json::from_str::<Value>(doc).ok())
            .and_then(|task| task_repository(&tx, &task).ok())
            .as_ref()
            != Some(slug)
    }) {
        tx.commit()?;
        return Ok(());
    }
    let reserved: bool = tx.query_row("SELECT EXISTS(SELECT 1 FROM landing_progress WHERE task=?1 AND report=?2 AND status='active')", params![work.task, work.report], |r| r.get(0))?;
    let authenticated =
        credentials::authenticate(root, fs::read_to_string(key)?.trim()).as_deref() == Some(actor);
    let authority = super::super::authority::find(
        &tx,
        actor,
        Some(&format!("task:{}", work.task)),
        super::super::generated::Capability::Manage,
    )?
    .is_some();
    if !valid
        || !authority
        || !reserved
        || !authenticated
        || lifecycle::main_session(&tx)?.as_deref() != Some(actor)
    {
        tx.commit()?;
        return Ok(());
    }
    let tx = if serial {
        let check = checks::snapshot(&tx, work)?;
        let owner = checks::reserve(&tx, work, &check)?;
        tx.commit()?;
        if !owner && pass.waiting(root, actor, work, &check)? {
            pass.reasons.push(format!(
                "Queue integration {} held. {}",
                check["head"], check["reason"]
            ));
            return Ok(());
        }
        observed = serial::advance(root, actor, work, &check)?;
        if let Some(reason) = observed["hold_reason"].as_str() {
            pass.reasons.push(reason.to_owned());
        }
        let tx = journal::store::begin(&mut db)?;
        // Preflight has no fence. Discard observations if the report or main changed.
        let live: bool = tx.query_row("SELECT EXISTS(SELECT 1 FROM tasks WHERE id=?1 AND json_extract(document,'$.latest_report')=?2 AND json_extract(document,'$.state.phase')='reported')", params![work.task,work.report], |r| r.get(0))?;
        if !live || lifecycle::main_session(&tx)?.as_deref() != Some(actor) {
            return Ok(());
        }
        checks::record(&tx, work, &observed)?;
        tx
    } else {
        freeze(&tx, root, actor, &observed)?;
        tx
    };
    review_comment(&tx, root, actor, work, &observed)?;
    let fenced: Option<String> = tx
        .query_row(
            "SELECT merged_commit FROM landing_install_fence WHERE task=?1 AND report=?2",
            params![work.task, work.report],
            |r| r.get(0),
        )
        .optional()?;
    let attempted: bool = tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM landing_queue_attempt WHERE task=?1 AND report=?2)",
        params![work.task, work.report],
        |r| r.get(0),
    )?;
    let rerun_seen: bool = tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM landing_rerun WHERE task=?1 AND report=?2 AND head=?3)",
        params![work.task, work.report, work.commit],
        |r| r.get(0),
    )?;
    let rerun_attempted = !super::generated::rerun_allowed(u64::from(rerun_seen));
    let result = if serial {
        observed.clone()
    } else {
        super::pass_observed(
            root,
            provider,
            work,
            fenced.as_deref(),
            attempted,
            rerun_attempted,
            observed.clone(),
        )?
    };
    tx.execute(
        "UPDATE landing_progress SET review_commit=?1, review_receipt=?2 WHERE task=?3 AND report=?4",
        params![result["review_commit"].as_str(), result["review_receipt"].as_str(), work.task, work.report],
    )?;
    match result["action"].as_str() {
        Some("fence_install") => {
            let commit = result["merged_commit"]
                .as_str()
                .filter(|s| super::oid(s))
                .ok_or("Missing merged revision for install fence")?;
            tx.execute("INSERT INTO landing_install_fence(task,report,merged_commit) VALUES(?1,?2,?3) ON CONFLICT(task) DO UPDATE SET report=excluded.report,merged_commit=excluded.merged_commit", params![work.task, work.report, commit])?;
        }
        Some("rerun") => {
            tx.execute("INSERT INTO landing_rerun(task,report,head) VALUES(?1,?2,?3) ON CONFLICT(task) DO UPDATE SET report=excluded.report,head=excluded.head", params![work.task, work.report, work.commit])?;
        }
        Some("prepare_install") => {
            let merged = result["merged_commit"]
                .as_str()
                .ok_or("Missing merged revision")?
                .to_owned();
            tx.commit()?;
            super::send_prepare(root, provider, work, &merged)?;
            return Ok(());
        }
        Some("reserve_enqueue") => {
            tx.execute("INSERT INTO landing_queue_attempt(task,report) VALUES(?1,?2) ON CONFLICT(task) DO UPDATE SET report=excluded.report", params![work.task, work.report])?;
            tx.commit()?;
            super::send_enqueue(root, provider, work)?;
            return Ok(());
        }
        Some("done") => {
            tx.execute(
                "DELETE FROM landing_queue_attempt WHERE task=?1 AND report=?2",
                params![work.task, work.report],
            )?;
            tx.execute(
                "DELETE FROM landing_install_fence WHERE task=?1 AND report=?2",
                params![work.task, work.report],
            )?;
            tx.execute(
                "DELETE FROM landing_rerun WHERE task=?1 AND report=?2",
                params![work.task, work.report],
            )?;
            tx.execute(
                "UPDATE landing_progress SET status='done' WHERE task=?1 AND report=?2",
                params![work.task, work.report],
            )?;
        }
        Some("retry") => {
            tx.execute(
                "DELETE FROM landing_queue_attempt WHERE task=?1 AND report=?2",
                params![work.task, work.report],
            )?;
            tx.execute(
                "DELETE FROM landing_install_fence WHERE task=?1 AND report=?2",
                params![work.task, work.report],
            )?;
            tx.execute(
                "DELETE FROM landing_rerun WHERE task=?1 AND report=?2",
                params![work.task, work.report],
            )?;
            let before_conflict = rounds(&tx, "landing_conflict_rounds", &work.task)?;
            let before_review = rounds(&tx, "landing_review_rounds", &work.task)?;
            let mut body = None;
            if observed["conflict"] == true {
                if super::generated::conflict_resume_allowed(before_conflict) {
                    let n = bump(&tx, "landing_conflict_rounds", &work.task)?;
                    body = Some(retry_body(work, &observed, n, before_review));
                }
            } else if observed["review"] == "blocker" {
                if super::generated::review_allowed(before_review) {
                    let n = bump(&tx, "landing_review_rounds", &work.task)?;
                    body = Some(retry_body(work, &observed, before_conflict, n));
                }
            } else {
                body = Some(retry_body(work, &observed, before_conflict, before_review));
            }
            if let Some(text) = body {
                comment(&tx, root, actor, work, text)?;
            }
            tx.execute(
                "UPDATE landing_progress SET status='retry' WHERE task=?1 AND report=?2",
                params![work.task, work.report],
            )?;
        }
        Some("wait")
            if super::generated::release_fence(
                result["queue"] == true,
                result["merged"] == true,
                super::generated::Action::Wait,
            ) =>
        {
            tx.execute(
                "DELETE FROM landing_install_fence WHERE task=?1 AND report=?2",
                params![work.task, work.report],
            )?;
        }
        _ => (),
    }
    tx.commit()?;
    if serial && result["action"] == "done" {
        serial::cleanup(root, work)?;
    }
    Ok(())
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
    let result = tick(root, &provider, &key, &mut hold);
    if hold != *last_hold {
        if let Some(reason) = &hold {
            eprintln!("{reason}");
        }
        *last_hold = hold;
    }
    result
}
