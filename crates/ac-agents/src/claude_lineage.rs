//! Conservative ancestry lookup at a Claude tool invocation boundary.
//!
//! The caller must read a complete, stable transcript snapshot and authenticate the hook's
//! session and tool ID. This function does not establish human authorship or workspace authority.
use crate::{Event, Result, agent};
use serde_json::Value;
use std::{
    collections::{HashMap, HashSet},
    fs::{self, File, Metadata},
    io::{BufRead, BufReader, Read},
    path::Path,
};

/// Complete bytes and parsed rows of a stable, bounded transcript snapshot.
pub struct Snapshot {
    pub bytes: Vec<u8>,
    pub records: Vec<Value>,
}

/// Capture the exact complete file, rejecting concurrent writes and partial or malformed rows.
/// An oversized or unavailable transcript is unknown, never a silently truncated prefix.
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

fn same_file(a: &Metadata, b: &Metadata) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if a.dev() != b.dev()
            || a.ino() != b.ino()
            || a.ctime() != b.ctime()
            || a.ctime_nsec() != b.ctime_nsec()
        {
            return false;
        }
    }
    a.len() == b.len()
        && matches!(
            a.modified()
                .and_then(|time| b.modified().map(|other| time == other)),
            Ok(true)
        )
}

/// Return the source events on the unique parent chain ending at a tool invocation.
/// A missing or ambiguous anchor, parent, session, or cycle is an error, never an empty prefix.
pub fn sources(records: &[Value], session: &str, tool_id: &str) -> Result<Vec<Event>> {
    if session.is_empty() || tool_id.is_empty() {
        return Err("A session and tool invocation ID are required".into());
    }
    let mut rows = HashMap::new();
    let mut anchor = None;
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
                .filter(|block| block["type"] == "tool_use" && block["id"] == tool_id)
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
        match row.get("parentUuid") {
            Some(Value::Null) => break,
            Some(Value::String(parent)) if !parent.is_empty() => next = parent,
            _ => return Err("Transcript ancestor has no explicit parent boundary".into()),
        }
    }
    events.reverse();
    Ok(events)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn row(id: &str, parent: Value, kind: &str, content: Value) -> Value {
        json!({"uuid":id,"parentUuid":parent,"sessionId":"session","timestamp":"2026-12-10T00:00:00Z","type":kind,"isSidechain":false,"message":{"content":content}})
    }
    fn prompt(id: &str, parent: Value, text: &str) -> Value {
        let mut value = row(id, parent, "user", json!(text));
        value["promptSource"] = json!("typed");
        value["origin"] = json!({"kind":"human"});
        value
    }
    fn call(id: &str, parent: Value, tool: &str) -> Value {
        row(
            id,
            parent,
            "assistant",
            json!([{"type":"tool_use","id":tool,"name":"Bash"}]),
        )
    }
    fn queued(id: &str, parent: Value, text: &str) -> Value {
        let mut value = row(id, parent, "attachment", Value::Null);
        value["attachment"] = json!({"type":"queued_command","commandMode":"prompt","prompt":text,"origin":{"kind":"human"}});
        value
    }
    #[test]
    fn queued_input_is_selected_by_tool_ancestry_not_prompt_identity_or_latest_row() {
        let records = vec![
            prompt("a", Value::Null, "first"),
            call("b", json!("a"), "one"),
            queued("c", json!("b"), "queued"),
            call("d", json!("c"), "two"),
            prompt("e", json!("b"), "rewound"),
        ];
        let ids = |tool| {
            sources(&records, "session", tool)
                .unwrap()
                .into_iter()
                .map(|e| e.id)
                .collect::<Vec<_>>()
        };
        assert_eq!(ids("one"), ["a"]);
        assert_eq!(ids("two"), ["a", "c"]);
    }
    #[test]
    fn incomplete_ambiguous_and_foreign_lineage_is_never_accepted() {
        let mut records = vec![
            prompt("a", Value::Null, "text"),
            call("b", json!("missing"), "one"),
        ];
        assert!(sources(&records, "session", "one").is_err());
        records[1]["parentUuid"] = json!("a");
        records[0]["parentUuid"] = json!("b");
        assert!(sources(&records, "session", "one").is_err());
        records[0]["parentUuid"] = Value::Null;
        records[0]["sessionId"] = json!("foreign");
        assert!(sources(&records, "session", "one").is_err());
        records[0]["sessionId"] = json!("session");
        records.push(call("c", json!("a"), "one"));
        assert!(sources(&records, "session", "one").is_err());
        records.pop();
        records.push(prompt("a", Value::Null, "duplicate"));
        assert!(sources(&records, "session", "one").is_err());
        records.pop();
        records[0]["isCompactSummary"] = json!(true);
        assert!(sources(&records, "session", "one").is_err());
        records[0]["isCompactSummary"] = json!(false);
        records.push(json!({"type":"user", "message":{"content":"unidentified"}}));
        assert!(sources(&records, "session", "one").is_err());
    }
    #[test]
    fn snapshot_refuses_partial_and_malformed_records() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("log.jsonl");
        std::fs::write(&path, b"{}\n{}").unwrap();
        assert!(snapshot(&path).is_err());
        std::fs::write(&path, b"{}\ninvalid\n").unwrap();
        assert!(snapshot(&path).is_err());
        std::fs::write(&path, b"{}\n").unwrap();
        let found = snapshot(&path).unwrap();
        assert_eq!(found.bytes, b"{}\n");
        assert_eq!(found.records, vec![json!({})]);
    }
}
