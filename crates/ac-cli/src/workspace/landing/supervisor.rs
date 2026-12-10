//! One opt-in local supervisor. The database writer transaction fences the selected report
//! against concurrent workspace commands through each bounded provider operation.
use super::{Result, Work, pass};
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
    let active: Option<(String, String)> = tx
        .query_row(
            "SELECT task,report FROM landing_progress WHERE status='active' ORDER BY task LIMIT 1",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    let mut candidates = Vec::new();
    {
        let mut rows = tx.prepare("SELECT document FROM tasks")?;
        for row in rows.query_map([], |r| r.get::<_, String>(0))? {
            let task: Value = serde_json::from_str(&row?)?;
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
        Some(
            candidates
                .into_iter()
                .find(|(_, w)| w.task == task && w.report == report)
                .ok_or(
                    "Active landing report changed or was cancelled; reconcile before continuing",
                )?
                .1,
        )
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
    let result = pass(root, provider, &work)?;
    match result["action"].as_str() {
        Some("done") => {
            tx.execute(
                "UPDATE landing_progress SET status='done' WHERE task=?1 AND report=?2",
                params![work.task, work.report],
            )?;
        }
        Some("retry") => {
            comment(&tx, root, &actor, &work)?;
            tx.execute(
                "UPDATE landing_progress SET status='retry' WHERE task=?1 AND report=?2",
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
