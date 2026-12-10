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
    /// A provider input-like record could not be represented by the adapter.
    pub input_unknown: bool,
    /// The most recent input-like record is unrepresented; do not select an older event.
    pub nearest_input_unknown: bool,
    /// SHA-256 of the Bash command in the pinned provider tool-use record.
    pub command_digest: String,
}

/// Resolve a completed pinned capture. Results are whole user events on the unique main-thread
/// parent chain, bounded to 8 MiB. Neither provider authorship nor task causation is inferred.
pub fn sources(db: &Connection, session: &str, tool: &str, digest: &str) -> Result<SourcePrefix> {
    let tx = db.unchecked_transaction()?;
    let result = sources_in(&tx, session, tool, digest, None)?;
    tx.commit()?;
    Ok(result)
}

/// Return only input after a proven ancestor tool. A compaction boundary, missing or ambiguous
/// anchor, same-event parallel tools, or another branch cannot prove a follow-up relationship.
pub fn descendant_inputs(
    db: &Connection,
    session: &str,
    later: &str,
    prior: &str,
    digest: &str,
) -> Result<SourcePrefix> {
    let tx = db.unchecked_transaction()?;
    let result = sources_in(&tx, session, later, digest, Some(prior))?;
    tx.commit()?;
    Ok(result)
}

fn anchor(db: &Connection, session: &str, tool: &str, size: i64) -> Result<String> {
    let mut query = db.prepare("SELECT t.row_id,t.hits FROM tools t JOIN rows r ON r.session=t.session AND r.id=t.row_id WHERE t.session=?1 AND t.id=?2 AND r.finish<=?3 LIMIT 2")?;
    let matches = query
        .query_map(params![session, tool, size], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    if matches.len() != 1 || matches[0].1 != 1 {
        return Err("Tool invocation is absent or ambiguous".into());
    }
    Ok(matches[0].0.clone())
}

fn sources_in(
    db: &Connection,
    session: &str,
    tool: &str,
    digest: &str,
    prior: Option<&str>,
) -> Result<SourcePrefix> {
    let size: i64 = db
        .query_row(
            "SELECT size FROM heads WHERE session=?1 AND digest=?2",
            params![session, digest],
            |r| r.get(0),
        )
        .optional()?
        .ok_or("Pinned head is unknown")?;
    verify::verify_bytes(db, session, size, digest)?;
    let mut next = anchor(db, session, tool, size)?;
    let earlier = prior.map(|id| anchor(db, session, id, size)).transpose()?;
    if earlier.as_ref() == Some(&next) {
        return Err("Tool order is not established within one event".into());
    }
    let mut seen = HashSet::new();
    let mut events = Vec::new();
    let mut output = 0usize;
    let mut earlier_unknown = false;
    let mut input_unknown = false;
    let mut nearest_input_unknown = false;
    let mut nearest_seen = false;
    let mut command_digest = None;
    loop {
        if !seen.insert(next.clone()) {
            return Err("Cycle in transcript ancestry".into());
        }
        let (bytes, finish): (Vec<u8>, i64) = db
            .query_row(
                "SELECT body,finish FROM rows WHERE session=?1 AND id=?2 AND finish<=?3",
                params![session, &next, size],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?
            .ok_or("Transcript ancestor is missing")?;
        verify::verify_row(db, session, finish, &bytes)?;
        let row: Value = serde_json::from_slice(&bytes)?;
        if row["uuid"].as_str() != Some(next.as_str()) {
            return Err("Indexed transcript identity changed".into());
        }
        match ancestry_generated::ancestor_step(
            row["sessionId"].as_str() == Some(session),
            row["isSidechain"] == true,
            row["isCompactSummary"] == true,
        ) {
            AncestorStep::Reject => {
                return Err("Transcript ancestor is outside the verified main session".into());
            }
            AncestorStep::Boundary => {
                if prior.is_some() {
                    return Err("Compaction obscures the prior tool".into());
                }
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
        if earlier.as_deref() == Some(next.as_str()) {
            let valid = row["type"] == "assistant"
                && row["message"]["content"].as_array().is_some_and(|a| {
                    a.iter()
                        .any(|b| b["type"] == "tool_use" && b["id"].as_str() == prior)
                });
            if !valid {
                return Err("Prior tool anchor is damaged".into());
            }
            break;
        }
        let decoded = agent("claude")
            .ok_or("Claude adapter unavailable")?
            .decode(&row)?
            .event;
        match decoded {
            Some(event) if ancestry_generated::source_member(event.role == "user") => {
                nearest_seen = true;
                output = output
                    .checked_add(bytes.len())
                    .ok_or("Source size overflow")?;
                if output > OUTPUT_LIMIT {
                    return Err("Source prefix exceeds the output limit".into());
                }
                events.push(event);
            }
            None if unrepresented_input(&row) => {
                input_unknown = true;
                if !nearest_seen {
                    nearest_input_unknown = true;
                    nearest_seen = true;
                }
            }
            _ => {}
        }
        match crate::claude_lineage::parent(&row)? {
            Some(parent) => next = parent.to_owned(),
            None if prior.is_some() => return Err("Prior tool is not an ancestor".into()),
            None => break,
        }
    }
    events.reverse();
    Ok(SourcePrefix {
        events,
        earlier_unknown,
        input_unknown,
        nearest_input_unknown,
        command_digest: command_digest.ok_or("Missing tool command")?,
    })
}

/// Provider-internal metadata and pure tool results are not user input. A missing prompt marker
/// on any other user row is uncertain, rather than evidence that an older prompt is current.
fn unrepresented_input(row: &Value) -> bool {
    if row["isMeta"] == true || row["isApiErrorMessage"] == true {
        return false;
    }
    if row["type"] == "attachment" {
        return row["attachment"]["type"] == "queued_command"
            && row["attachment"]["commandMode"] == "prompt"
            && row["attachment"]["isMeta"] != true;
    }
    if row["type"] != "user" || row["promptSource"] == "system" {
        return false;
    }
    let pure_result = row["message"]["content"].as_array().is_some_and(|blocks| {
        !blocks.is_empty() && blocks.iter().all(|b| b["type"] == "tool_result")
    });
    !pure_result
}
