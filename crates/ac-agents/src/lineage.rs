//! Minimal ancestry lookup: nearest verified input before a tool call.
//! No older substitution, no later leak: only ancestors of the tool event.
//! Unknown on missing/ambiguous/cycle, never empty.

use crate::{Event, Result, agent};
use serde_json::Value;
use std::{
    collections::{HashMap, HashSet},
    fs::{self, File},
    io::{BufRead, BufReader, Read},
    path::Path,
};

fn same_file(a: &std::fs::Metadata, b: &std::fs::Metadata) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        a.dev() == b.dev() && a.ino() == b.ino()
    }
    #[cfg(not(unix))]
    {
        a.len() == b.len() && a.modified().ok() == b.modified().ok()
    }
}

pub struct Snapshot {
    pub bytes: Vec<u8>,
    pub records: Vec<Value>,
}

pub fn snapshot(path: &Path) -> Result<Snapshot> {
    const LIMIT: u64 = 64 * 1024 * 1024;
    let file = File::open(path)?;
    let before = file.metadata()?;
    if !before.is_file() || before.len() > LIMIT {
        return Err("Transcript is not a bounded regular file".into());
    }
    let mut bytes = Vec::new();
    (&file).take(LIMIT + 1).read_to_end(&mut bytes)?;
    let after = file.metadata()?;
    let named = fs::metadata(path)?;
    if !same_file(&before, &after)
        || !same_file(&before, &named)
        || bytes.len() as u64 != before.len()
    {
        return Err("Transcript changed while capturing it".into());
    }
    if !bytes.is_empty() && !bytes.ends_with(b"\n") {
        return Err("Transcript has an incomplete final record".into());
    }
    let records = BufReader::new(bytes.as_slice())
        .lines()
        .map(|line| -> Result<Value> { Ok(serde_json::from_str(&line?)?) })
        .collect::<Result<Vec<_>>>()?;
    Ok(Snapshot { bytes, records })
}

/// Walk unique parent chain to tool_id, return user events in order.
/// Error on any ambiguity, missing parent, or foreign session.
pub fn sources(records: &[Value], session: &str, tool_id: &str) -> Result<Vec<Event>> {
    if session.is_empty() || tool_id.is_empty() {
        return Err("A session and tool invocation ID are required".into());
    }
    let mut rows: HashMap<&str, &Value> = HashMap::new();
    let mut anchor: Option<&str> = None;
    for row in records {
        let Some(id) = row["uuid"].as_str() else {
            if matches!(
                row["type"].as_str(),
                Some("user" | "assistant" | "attachment")
            ) {
                return Err("Transcript message has no identity".into());
            }
            continue;
        };
        if rows.insert(id, row).is_some() {
            return Err("Duplicate transcript event identity".into());
        }
        let matches = row["message"]["content"].as_array().map_or(0, |blocks| {
            blocks
                .iter()
                .filter(|b| b["type"] == "tool_use" && b["id"] == tool_id)
                .count()
        });
        if matches > 1 {
            return Err("Duplicate tool invocation within transcript event".into());
        }
        if matches == 1 {
            if anchor.replace(id).is_some() {
                return Err("Ambiguous transcript tool invocation".into());
            }
            if row["type"] != "assistant" || row["isSidechain"] == true {
                return Err("Tool invocation is not in the main thread".into());
            }
        }
    }
    let mut next = anchor.ok_or("Tool invocation is absent from the transcript")?;
    let mut seen = HashSet::new();
    let mut events = Vec::new();
    loop {
        if !seen.insert(next) {
            return Err("Cycle in transcript ancestry".into());
        }
        let row = rows.get(next).ok_or("Transcript ancestor is missing")?;
        if row["isCompactSummary"] == true {
            return Err("A compacted summary cannot establish the earlier source prefix".into());
        }
        if row["sessionId"].as_str() != Some(session) || row["isSidechain"] == true {
            return Err("Transcript ancestor is outside the main session".into());
        }
        if let Some(event) = agent("claude")
            .ok_or("Claude adapter unavailable")?
            .decode(row)?
            .event
            && event.role == "user"
        {
            events.push(event);
        }
        match parent(row)? {
            Some(p) => next = p,
            None => break,
        }
    }
    events.reverse();
    Ok(events)
}

fn parent(row: &Value) -> Result<Option<&str>> {
    match row.get("parentUuid") {
        Some(Value::Null) => Ok(None),
        Some(Value::String(p)) if !p.is_empty() => Ok(Some(p)),
        _ => Err("Transcript ancestor has no explicit parent boundary".into()),
    }
}
