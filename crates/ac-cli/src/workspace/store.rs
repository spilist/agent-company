use super::{Result, operations, types::*, wiki};
use crate::{journal, storage};
use rusqlite::{Connection, params};
use serde_json::{Value, json};
use std::{fs, path::Path};

#[derive(Debug)]
pub struct ReceiptUncertain(pub(crate) String);
impl std::fmt::Display for ReceiptUncertain {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}
impl std::error::Error for ReceiptUncertain {}

pub fn initialize(root: &Path) -> Result<()> {
    storage::create_directory(root)?;
    let mut db = storage::database(&root.join("journal.sqlite3"))?;
    journal::store::begin(&mut db)?.commit()?;
    Ok(())
}

pub fn apply(root: &Path, request: &Request) -> Result<Value> {
    journal::store::validate_key(&request.key)?;
    storage::create_directory(root)?;
    let mut db = storage::database(&root.join("journal.sqlite3"))?;
    let tx = journal::store::begin(&mut db)?;
    let encoded = serde_json::to_string(request)?;
    if let Some(receipt) = storage::replay(
        &tx,
        "SELECT request, receipt FROM workspace_requests WHERE key = ?1",
        &request.key,
        &encoded,
    )? {
        drop(tx);
        if matches!(request.command, Command::Publish { .. }) {
            wiki::finish(root, &request.key)?;
        }
        return Ok(receipt);
    }
    let at: String = tx.query_row("SELECT strftime('%Y-%m-%dT%H:%M:%fZ','now')", [], |row| {
        row.get(0)
    })?;
    let result = operations::execute(&tx, root, request, &at)?;
    let receipt = json!({"key":request.key,"recorded_at":at,"result":result});
    tx.execute(
        "INSERT INTO workspace_requests(key,request,receipt) VALUES (?1,?2,?3)",
        params![request.key, encoded, receipt.to_string()],
    )?;
    tx.commit().map_err(|e| {
        ReceiptUncertain(format!(
            "Commit outcome unknown ({e}); retry the identical request."
        ))
    })?;
    fs::File::open(root)
        .and_then(|f| f.sync_all())
        .map_err(|e| {
            ReceiptUncertain(format!(
                "Committed but directory sync failed ({e}); retry the identical request."
            ))
        })?;
    if matches!(request.command, Command::Publish { .. }) {
        wiki::finish(root, &request.key)?;
    }
    Ok(receipt)
}

pub fn show(root: &Path, session: Option<&str>) -> Result<View> {
    let mut db = Connection::open_with_flags(
        root.join("journal.sqlite3"),
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
    )?;
    db.busy_timeout(std::time::Duration::from_secs(5))?;
    let tx = db.transaction()?;
    let version: u32 = tx.pragma_query_value(None, "user_version", |row| row.get(0))?;
    if version != 3 {
        return Err("Workspace requires journal schema 3; start its server or apply a workspace request first".into());
    }
    if let Some(id) = session {
        load_session(&tx, id)?;
    }
    let mut journal = journal::store::show_in(&tx, root, None)?;
    let sessions = journal::store::query(
        &tx,
        "SELECT document FROM workspace_sessions ORDER BY id",
        [],
    )?;
    let threads: Vec<Thread> = tx
        .prepare("SELECT task, session FROM workspace_threads ORDER BY task")?
        .query_map([], |row| {
            Ok(Thread {
                task: row.get(0)?,
                session: row.get(1)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?
        .into_iter()
        .filter(|thread| session.is_none_or(|id| thread.session == id))
        .collect();
    let mut comments = Vec::new();
    let mut statement = tx.prepare(
        "SELECT sequence,id,task,actor,body,recorded_at FROM workspace_comments ORDER BY sequence",
    )?;
    let rows = statement.query_map([], |row| {
        Ok(Comment {
            sequence: row.get(0)?,
            id: row.get(1)?,
            task: row.get(2)?,
            actor: row.get(3)?,
            body: row.get(4)?,
            recorded_at: row.get(5)?,
            acknowledged_by: vec![],
        })
    })?;
    for row in rows {
        let mut comment = row?;
        if !threads.iter().any(|t| t.task == comment.task) {
            continue;
        }
        comment.acknowledged_by = tx.prepare("SELECT session FROM workspace_acknowledgements WHERE comment = ?1 ORDER BY session")?
            .query_map([&comment.id], |row| row.get(0))?.collect::<rusqlite::Result<_>>()?;
        comments.push(comment);
    }
    journal
        .tasks
        .retain(|task| threads.iter().any(|t| t.task == task.id));
    journal
        .missions
        .retain(|mission| journal.tasks.iter().any(|t| t.mission == mission.id));
    journal.entries.retain(|entry| {
        journal.tasks.iter().any(|t| t.id == entry.receipt.object)
            || journal
                .missions
                .iter()
                .any(|m| m.id == entry.receipt.object)
    });
    let wiki = wiki::project(&tx, root, &journal.tasks)?;
    Ok(View {
        schema: "ac.workspace.v1",
        journal,
        sessions,
        threads,
        comments,
        wiki,
    })
}

pub fn load_session(db: &Connection, id: &str) -> Result<Session> {
    journal::store::load(
        db,
        "SELECT document FROM workspace_sessions WHERE id = ?1",
        id,
    )
}
