use super::{
    Event, Result,
    codex::{Parsed, Snapshot, required},
    statements::Marks,
};
use serde_json::{Value, json};
use std::path::Path;

/// Whether journal admission may cite the event as a person's source. Codex events keep the
/// role-only rule until their origin migration; a Claude Code event needs a recorded human origin.
pub fn citable(event: &Event) -> bool {
    event.role == "user" && (event.origin == "user" || row(event).is_none())
}

/// The original row of an event this adapter archived.
pub(super) fn row(event: &Event) -> Option<&Value> {
    let row = &event.record["payload"];
    (row["uuid"].is_string() && row["sessionId"].is_string()).then_some(row)
}

/// Reads the origin fields of a user row or a queued-prompt attachment row.
pub(super) fn marks(row: &Value) -> Marks {
    let queued = &row["attachment"];
    let kind = row["origin"]["kind"]
        .as_str()
        .or(queued["origin"]["kind"].as_str());
    let source = row["promptSource"].as_str();
    Marks {
        person: kind == Some("human"),
        automated: kind.is_some_and(|kind| kind != "human") || source == Some("system"),
        meta: row["isMeta"] == true || queued["isMeta"] == true,
        summary: row["isCompactSummary"] == true,
        sidechain: row["isSidechain"] == true,
        headless: source == Some("sdk")
            || row["entrypoint"]
                .as_str()
                .is_some_and(|entry| entry.starts_with("sdk")),
    }
}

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

/// A prompt sent while a turn ran; the CLI writes it as an attachment row, not a user row.
fn queued(record: &Value) -> Result<Option<Event>> {
    let attachment = &record["attachment"];
    let content = match &attachment["prompt"] {
        Value::String(text) => vec![json!({"type": "text", "text": text})],
        Value::Array(blocks) => blocks.clone(),
        _ => return Ok(None),
    };
    if attachment["type"] != "queued_command"
        || attachment["commandMode"] != "prompt"
        || attachment["isMeta"] == true
        || record["isSidechain"] == true
    {
        return Ok(None);
    }
    let origin = if attachment["origin"]["kind"] == "human" {
        "user"
    } else {
        "unknown"
    };
    Ok(Some(Event {
        id: required(record, "uuid")?.into(),
        timestamp: required(record, "timestamp")?.into(),
        kind: "message".into(),
        role: "user".into(),
        origin: origin.into(),
        content,
        record: json!({"timestamp": record["timestamp"], "payload": record}),
    }))
}

fn decode(record: &Value) -> Result<Option<Event>> {
    if record["type"] == "attachment" {
        return queued(record);
    }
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
    if record["isApiErrorMessage"] == true {
        return Ok(None);
    }
    let (kind, origin, content) = if !assistant {
        // Tool results travel as user-role rows; like Codex tool outputs they are not messages.
        if blocks.iter().all(|block| block["type"] == "tool_result") {
            return Ok(None);
        }
        // Only a row the CLI marks as a submitted prompt is received. Rows it wrote itself (meta,
        // command, interrupt, compaction-summary, teammate and notification rows) carry no such
        // mark in some versions, so absence of the mark cannot be read as a person's prompt.
        if record["isMeta"] == true
            || record["isCompactSummary"] == true
            || matches!(record["promptSource"].as_str(), None | Some("system"))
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
