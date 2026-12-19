//! Written text its author has not sent. A draft is kept beside the message record, not in it:
//! no request log, source, digest, coverage or delivery reads this table.
pub mod generated;

use super::{Result, operations, threads, types::*};
use crate::journal;
use generated::Draft as Outcome;
use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;
use serde_json::Value;
use std::path::Path;

#[derive(Serialize)]
pub struct Draft {
    pub id: String,
    /// What a change or removal names as read; it grows with every change.
    pub revision: u64,
    /// The `comment` or `discuss` command that sends this draft when posted under `id`.
    pub command: Value,
    pub written_at: String,
    pub revised_at: String,
}

fn accepted(outcome: Outcome) -> Result<()> {
    match outcome {
        Outcome::Accepted => Ok(()),
        refused => Err(generated::draft_refusal(refused).into()),
    }
}

/// The owner, revision and command the id holds now.
fn stored(db: &Connection, id: &str) -> Result<Option<(String, u64, String)>> {
    let row = db
        .query_row(
            "SELECT owner,revision,command FROM workspace_drafts WHERE id=?1",
            [id],
            |r| Ok((r.get(0)?, r.get::<_, i64>(1)?, r.get(2)?)),
        )
        .optional()?;
    row.map(|(owner, revision, command)| Ok((owner, u64::try_from(revision)?, command)))
        .transpose()
}

/// The drafts `viewer` wrote, in the order written.
pub fn all(db: &Connection, viewer: Option<&str>) -> Result<Vec<Draft>> {
    let Some(viewer) = viewer else {
        return Ok(vec![]);
    };
    let rows = db
        .prepare("SELECT owner,id,revision,command,written_at,revised_at FROM workspace_drafts ORDER BY sequence")?
        .query_map([], |r| {
            Ok((r.get::<_, String>(0)?, r.get(1)?, r.get::<_, i64>(2)?, r.get::<_, String>(3)?, r.get(4)?, r.get(5)?))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    rows.into_iter()
        .filter(|row| generated::mine(&row.0, viewer))
        .map(|(_, id, revision, command, written_at, revised_at)| {
            Ok(Draft {
                id,
                revision: u64::try_from(revision)?,
                command: serde_json::from_str(&command)?,
                written_at,
                revised_at,
            })
        })
        .collect()
}

/// Keeps `command` as the draft `id` of `actor`, new or in place of the revision `expected`.
pub fn keep(root: &Path, actor: &str, id: &str, expected: u64, command: Command) -> Result<Value> {
    journal::store::validate_key(id)?;
    if id.len() > 96 {
        return Err("A draft id is a request key of at most 96 bytes".into());
    }
    let mut db = crate::storage::database(&root.join("journal.sqlite3"))?;
    let tx = journal::store::begin(&mut db)?;
    let (body, images) = match &command {
        Command::Comment {
            thread,
            body,
            images,
            ..
        } => {
            threads::target(&tx, thread)?;
            (body, images)
        }
        Command::Discuss {
            target,
            body,
            images,
            ..
        } => {
            threads::validate_target(&tx, target)?;
            (body, images)
        }
        _ => return Err("A draft holds a message for a conversation or a new conversation".into()),
    };
    let images = images.as_deref().unwrap_or(&[]);
    if images.is_empty() || !body.is_empty() {
        operations::nonblank(body, "Message")?;
    }
    super::vault::question_secret::reject_known_leaks(&tx, body)?;
    super::images::message_content(&tx, &command, images)?;
    let held = stored(&tx, id)?;
    let own = held
        .as_ref()
        .is_some_and(|row| generated::mine(&row.0, actor));
    let count: i64 = tx.query_row(
        "SELECT COUNT(*) FROM workspace_drafts WHERE owner=?1",
        [actor],
        |r| r.get(0),
    )?;
    let spent = tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM workspace_requests WHERE key=?1)",
        [id],
        |r| r.get(0),
    )?;
    accepted(generated::keep(
        held.map(|row| row.1),
        own,
        expected,
        u64::try_from(count)?,
        spent,
    ))?;
    let at: String = tx.query_row("SELECT strftime('%Y-%m-%dT%H:%M:%fZ','now')", [], |r| {
        r.get(0)
    })?;
    tx.execute(
        "INSERT INTO workspace_drafts(id,owner,revision,command,written_at,revised_at) VALUES (?1,?2,1,?3,?4,?4) ON CONFLICT(id) DO UPDATE SET revision=revision+1,command=excluded.command,revised_at=excluded.revised_at",
        params![id, actor, serde_json::to_string(&command)?, at],
    )?;
    let draft = all(&tx, Some(actor))?
        .into_iter()
        .find(|draft| draft.id == id)
        .ok_or("The draft was not kept")?;
    tx.commit()?;
    Ok(serde_json::to_value(draft)?)
}

/// Removes the draft `id` of `actor` at the revision `expected`.
pub fn remove(root: &Path, actor: &str, id: &str, expected: u64) -> Result<Value> {
    let mut db = crate::storage::database(&root.join("journal.sqlite3"))?;
    let tx = journal::store::begin(&mut db)?;
    let held = stored(&tx, id)?;
    let own = held
        .as_ref()
        .is_some_and(|row| generated::mine(&row.0, actor));
    accepted(generated::remove(held.map(|row| row.1), own, expected))?;
    tx.execute("DELETE FROM workspace_drafts WHERE id=?1", [id])?;
    tx.commit()?;
    Ok(serde_json::json!({"id": id}))
}

/// A request posted under a draft's id sends that draft: it must be its author's and equal to
/// what is stored, and it removes the draft in the transaction that records the message.
pub fn leave(db: &Connection, request: &Request) -> Result<()> {
    let Some((owner, _, command)) = stored(db, &request.key)? else {
        return accepted(generated::post(false, false, false));
    };
    let same = command == serde_json::to_string(&request.command)?;
    accepted(generated::post(
        true,
        generated::mine(&owner, &request.actor),
        same,
    ))?;
    db.execute("DELETE FROM workspace_drafts WHERE id=?1", [&request.key])?;
    Ok(())
}
