use super::{OUTPUT_LIMIT, verify};
use crate::ancestry_generated::{self, AncestorStep};
use crate::{Event, Result, agent};
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::HashSet;

/// The suffix after compaction is preserved, but says nothing about the missing earlier prefix.
pub struct SourcePrefix {
    pub events: Vec<Event>,
    pub earlier_unknown: bool,
    /// SHA-256 of the Bash command in the pinned provider tool-use record.
    pub command_digest: String,
}

/// Resolve a completed pinned capture. Results are whole user events on the unique main-thread
/// parent chain, bounded to 8 MiB. Neither provider authorship nor task causation is inferred.
pub fn sources(db: &Connection, tool: &str, digest: &str) -> Result<SourcePrefix> {
    let tx = db.unchecked_transaction()?;
    let result = sources_in(&tx, tool, digest)?;
    tx.commit()?;
    Ok(result)
}

fn sources_in(db: &Connection, tool: &str, digest: &str) -> Result<SourcePrefix> {
    let session: String =
        db.query_row("SELECT session FROM capture WHERE id=1", [], |r| r.get(0))?;
    let size: i64 = db
        .query_row("SELECT size FROM heads WHERE digest=?1", [digest], |r| {
            r.get(0)
        })
        .optional()?
        .ok_or("Pinned head is unknown")?;
    verify::verify_bytes(db, size, digest)?;
    let mut query = db.prepare("SELECT t.row_id,t.hits FROM tools t JOIN rows r ON r.id=t.row_id WHERE t.id=?1 AND r.finish<=?2 LIMIT 2")?;
    let matches = query
        .query_map(params![tool, size], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    if matches.len() != 1 || matches[0].1 != 1 {
        return Err("Tool invocation is absent or ambiguous".into());
    }
    let mut next = matches[0].0.clone();
    let mut seen = HashSet::new();
    let mut events = Vec::new();
    let mut output = 0usize;
    let mut earlier_unknown = false;
    let mut command_digest = None;
    loop {
        if !seen.insert(next.clone()) {
            return Err("Cycle in transcript ancestry".into());
        }
        let (bytes, finish): (Vec<u8>, i64) = db
            .query_row(
                "SELECT body,finish FROM rows WHERE id=?1 AND finish<=?2",
                params![&next, size],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?
            .ok_or("Transcript ancestor is missing")?;
        verify::verify_row(db, finish, &bytes)?;
        let row: Value = serde_json::from_slice(&bytes)?;
        if row["uuid"].as_str() != Some(next.as_str()) {
            return Err("Indexed transcript identity changed".into());
        }
        match ancestry_generated::ancestor_step(
            row["sessionId"].as_str() == Some(session.as_str()),
            row["isSidechain"] == true,
            row["isCompactSummary"] == true,
        ) {
            AncestorStep::Reject => {
                return Err("Transcript ancestor is outside the verified main session".into());
            }
            AncestorStep::Boundary => {
                earlier_unknown = true;
                break;
            }
            AncestorStep::Visit => {}
        }
        if seen.len() == 1
            && (row["type"] != "assistant"
                || !row["message"]["content"].as_array().is_some_and(|a| {
                    a.iter()
                        .any(|b| b["type"] == "tool_use" && b["id"].as_str() == Some(tool))
                }))
        {
            return Err("Tool invocation is not in an assistant event".into());
        }
        if seen.len() == 1 {
            let command = row["message"]["content"]
                .as_array()
                .and_then(|a| {
                    a.iter()
                        .find(|b| b["type"] == "tool_use" && b["id"].as_str() == Some(tool))
                })
                .filter(|b| b["name"] == "Bash")
                .and_then(|b| b["input"]["command"].as_str())
                .ok_or("Tool invocation is not a Bash command")?;
            command_digest = Some(
                Sha256::digest(command.as_bytes())
                    .iter()
                    .map(|b| format!("{b:02x}"))
                    .collect(),
            );
        }
        if let Some(event) = agent("claude")
            .ok_or("Claude adapter unavailable")?
            .decode(&row)?
            .event
            && ancestry_generated::source_member(event.role == "user")
        {
            output = output
                .checked_add(bytes.len())
                .ok_or("Source size overflow")?;
            if output > OUTPUT_LIMIT {
                return Err("Source prefix exceeds the output limit".into());
            }
            events.push(event);
        }
        match crate::claude_lineage::parent(&row)? {
            Some(parent) => next = parent.to_owned(),
            None => break,
        }
    }
    events.reverse();
    Ok(SourcePrefix {
        events,
        earlier_unknown,
        command_digest: command_digest.ok_or("Missing tool command")?,
    })
}
