use super::{
    Event, Result,
    codex::{Parsed, Snapshot, required},
};
use serde_json::{Value, json};
use std::path::Path;

/// Reads a Claude Code transcript; rows outside the main thread stay in the archived source only.
pub fn read(path: &Path) -> Result<Snapshot> {
    Snapshot::read_with(path, "Claude Code transcript", |record| {
        Ok(Parsed {
            session: record["sessionId"].as_str().map(str::to_owned),
            event: decode(record)?,
            rollback: false,
        })
    })
}

fn decode(record: &Value) -> Result<Option<Event>> {
    let assistant = record["type"] == "assistant";
    if !(assistant || record["type"] == "user") || record["isSidechain"] == true {
        return Ok(None);
    }
    let blocks = match &record["message"]["content"] {
        Value::String(text) => vec![json!({"type": "text", "text": text})],
        Value::Array(blocks) => blocks.clone(),
        _ => return Err("message content must be text or an array".into()),
    };
    let has = |kind: &str| blocks.iter().any(|block| block["type"] == kind);
    let (kind, origin, content) = if !assistant {
        // Tool results travel as user-role rows; like Codex tool outputs they are not messages.
        if blocks.iter().all(|block| block["type"] == "tool_result") {
            return Ok(None);
        }
        // Journal source admission still accepts any user-role event, so rows the CLI wrote itself
        // (meta, command, compaction-summary and notification rows) are not received as messages.
        if record["isMeta"] == true
            || record["isCompactSummary"] == true
            || record["promptSource"] == "system"
            || (!record["rowSource"].is_null() && record["promptSource"].is_null())
        {
            return Ok(None);
        }
        let origin = if record["origin"]["kind"] == "human" {
            "user"
        } else {
            "unknown"
        };
        ("message", origin, blocks)
    } else if has("text") {
        let visible = blocks
            .iter()
            .filter(|block| {
                !matches!(
                    block["type"].as_str(),
                    Some("thinking" | "redacted_thinking")
                )
            })
            .cloned()
            .collect();
        ("message", "assistant", visible)
    } else if let Some(question) = blocks
        .iter()
        .find(|block| block["type"] == "tool_use" && block["name"] == "AskUserQuestion")
    {
        let text = serde_json::to_string(&question["input"])?;
        (
            "question",
            "assistant",
            vec![json!({"type": "question", "text": text})],
        )
    } else {
        return Ok(None);
    };
    Ok(Some(Event {
        id: required(record, "uuid")?.into(),
        timestamp: required(record, "timestamp")?.into(),
        kind: kind.into(),
        role: if assistant { "assistant" } else { "user" }.into(),
        origin: origin.into(),
        content,
        record: json!({"timestamp": record["timestamp"], "payload": record}),
    }))
}
