//! One opt-in local supervisor. The database writer transaction fences the selected report
//! against concurrent workspace commands through each bounded provider operation.
use super::{Result, Work};
use crate::{
    journal, storage,
    workspace::{
        credentials, drafts, lifecycle, operations,
        types::{Command, Request},
    },
};
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
    time::Duration,
};

fn comment(db: &Connection, root: &Path, main: &str, work: &Work) -> Result<()> {
    let digest = storage::digest(format!("{}:{}", work.task, work.report).as_bytes());
    let request = Request {
        key: format!("repair-{}", &digest[..32]),
        actor: main.into(),
        acting: None,
        command: Command::Comment {
            thread: work.task.clone(),
            body: format!(
                "보고 {}의 변경을 최신 main에 맞추고 검증을 통과시켜 주세요. 이전 커밋: {}",
                work.report, work.commit
            ),
            images: None,
            in_reply_to: None,
            outcome: None,
            reason: None,
        },
    };
    let encoded = serde_json::to_string(&request)?;
    if storage::replay::<Value>(
        db,
        "SELECT request,receipt FROM workspace_requests WHERE key=?1",
        &request.key,
        &encoded,
    )?
    .is_some()
    {
        return Ok(());
    }
    let at: String = db.query_row("SELECT strftime('%Y-%m-%dT%H:%M:%fZ','now')", [], |r| {
        r.get(0)
    })?;
    drafts::leave(db, &request)?;
    let authority = operations::decision_authority(db, &request)?;
    let result = operations::execute(db, root, &request, &at)?;
    let receipt = json!({"key":request.key,"actor":request.actor,"boundary":"authenticated_workspace","authority":authority,"recorded_at":at,"result":result});
    db.execute(
        "INSERT INTO workspace_requests(key,request,receipt) VALUES(?1,?2,?3)",
        params![request.key, encoded, receipt.to_string()],
    )?;
    Ok(())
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

pub(super) fn task_repository(db: &Connection, task: &Value) -> Result<String> {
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

/// Select one current report and progress it. Only one report remains active until done or retry.
pub fn tick(root: &Path, provider: &Path, key: &Path) -> Result<Option<Duration>> {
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
    let active: Option<(String, String)> = tx
        .query_row(
            "SELECT task,report FROM landing_progress WHERE status='active' ORDER BY task LIMIT 1",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    let scope = builtin_scope(&tx, provider)?;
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
    let was_active = active.is_some();
    let selected = if let Some((task, report)) = active {
        match candidates
            .into_iter()
            .find(|(_, w)| w.task == task && w.report == report)
        {
            Some((_, work)) => Some(work),
            None => {
                let fenced: bool = tx.query_row("SELECT EXISTS(SELECT 1 FROM landing_install_fence WHERE task=?1 AND report=?2)", params![task,report], |r| r.get(0))?;
                if fenced || root.join("landing-install.json").exists() {
                    return Err("Stale report has an uncertain installation; reconcile its unit before continuing".into());
                }
                tx.execute(
                    "DELETE FROM landing_progress WHERE task=?1 AND report=?2 AND status='active'",
                    params![task, report],
                )?;
                tx.commit()?;
                return Ok(None);
            }
        }
    } else {
        candidates.into_iter().next().map(|(_, w)| w)
    };
    let Some(work) = selected else {
        tx.commit()?;
        return Ok(Some(Duration::from_secs(2)));
    };
    tx.execute("INSERT INTO landing_progress(task,report,status) VALUES(?1,?2,'active') ON CONFLICT(task) DO UPDATE SET report=excluded.report,status='active'", params![work.task,work.report])?;
    if !was_active {
        tx.commit()?;
        return Ok(Some(Duration::from_secs(2)));
    }
    // Observation may involve several network calls. Release the SQLite writer while reading,
    // then revalidate report identity, main authority and reservation before any effect.
    tx.commit()?;
    let observed = super::observe(root, provider, &work)?;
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
        return Ok(None);
    }
    let reserved: bool = tx.query_row("SELECT EXISTS(SELECT 1 FROM landing_progress WHERE task=?1 AND report=?2 AND status='active')", params![work.task,work.report], |r| r.get(0))?;
    let authenticated = credentials::authenticate(root, fs::read_to_string(key)?.trim()).as_deref()
        == Some(actor.as_str());
    let authority = super::super::authority::find(
        &tx,
        &actor,
        Some(&format!("task:{}", work.task)),
        super::super::generated::Capability::Manage,
    )?
    .is_some();
    if !valid
        || !authority
        || !reserved
        || !authenticated
        || lifecycle::main_session(&tx)?.as_deref() != Some(actor.as_str())
    {
        tx.commit()?;
        return Ok(None);
    }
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
    let result = super::pass_observed(
        root,
        provider,
        &work,
        fenced.as_deref(),
        attempted,
        observed,
    )?;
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
            tx.execute("INSERT INTO landing_install_fence(task,report,merged_commit) VALUES(?1,?2,?3) ON CONFLICT(task) DO UPDATE SET report=excluded.report,merged_commit=excluded.merged_commit", params![work.task,work.report,commit])?;
        }
        Some("prepare_install") => {
            let merged = result["merged_commit"]
                .as_str()
                .ok_or("Missing merged revision")?
                .to_owned();
            tx.commit()?;
            super::send_prepare(root, provider, &work, &merged)?;
            return Ok(None);
        }
        Some("reserve_enqueue") => {
            tx.execute("INSERT INTO landing_queue_attempt(task,report) VALUES(?1,?2) ON CONFLICT(task) DO UPDATE SET report=excluded.report", params![work.task,work.report])?;
            tx.commit()?;
            super::send_enqueue(root, provider, &work)?;
            return Ok(None);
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
            comment(&tx, root, &actor, &work)?;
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
    Ok(Some(Duration::from_secs(2)))
}

pub fn configured(root: &Path) -> Result<Option<Duration>> {
    let Some(provider) = std::env::var_os("AC_LANDING_PROVIDER").map(PathBuf::from) else {
        return Ok(Some(Duration::MAX));
    };
    let key = std::env::var_os("AC_LANDING_KEY")
        .map(PathBuf::from)
        .ok_or("Set AC_LANDING_KEY to the current main credential")?;
    tick(root, &provider, &key)
}
