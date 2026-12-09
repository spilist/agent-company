use super::{Agent, Decoded, Event, Hook, Lineage, Marks, Result, Tail, Turn, Vars, required};
use serde_json::{Value, json};
use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
};

pub struct Claude;

/// The original row of an event this adapter archived.
pub(super) fn row(event: &Event) -> Option<&Value> {
    let row = &event.record["payload"];
    Claude.owns(row).then_some(row)
}

impl Agent for Claude {
    fn decode(&self, record: &Value) -> Result<Decoded> {
        Ok(Decoded {
            session: record["sessionId"].as_str().map(str::to_owned),
            event: decode(record)?,
            ..Default::default()
        })
    }

    fn owns(&self, row: &Value) -> bool {
        row["uuid"].is_string() && row["sessionId"].is_string()
    }

    /// Reads the origin fields of a user row or a queued-prompt attachment row.
    fn marks(&self, row: &Value) -> Marks {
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

    fn lineage(&self, _: &str, _: &str, _: Option<&Value>) -> Lineage {
        Lineage {
            rollout: None,
            base: Err("this source records no selectable lineage".into()),
        }
    }

    fn hook(&self, pushed: &Value) -> Result<Option<Hook>> {
        super::pushed(pushed)
    }

    fn locate(&self, _: &Vars, _: &str, transcript: Option<&str>) -> Result<PathBuf> {
        Ok(transcript.ok_or("missing transcript_path")?.into())
    }

    /// Notifications can fill the tail after the person's last prompt; the terminal entry point
    /// still shows how the session was started.
    fn session_kind(&self, _: &Vars, _: &str, tail: &Tail) -> &'static str {
        let Some(tail) = tail() else {
            return "unknown";
        };
        let terminal = |row: &Value| {
            row["isSidechain"] != true
                && (row["origin"]["kind"] == "human" || row["entrypoint"] == "cli")
        };
        if tail.iter().any(terminal) {
            "interactive"
        } else if self
            .turns(&tail)
            .iter()
            .all(|turn| turn.origin == "assistant")
        {
            "unknown"
        } else {
            "headless"
        }
    }

    /// Follows parent links from the last main-thread record, so rewound branches are excluded.
    /// Records whose ancestry leaves the given records are not reached.
    fn turns(&self, records: &[Value]) -> Vec<Turn> {
        let by_id: HashMap<&str, &Value> = records
            .iter()
            .filter_map(|row| Some((row["uuid"].as_str()?, row)))
            .collect();
        let mut next = records
            .iter()
            .rev()
            .find(|row| row["uuid"].is_string() && row["isSidechain"] != true);
        let mut seen = HashSet::new();
        let mut turns = Vec::new();
        while let Some(row) = next {
            if !seen.insert(row["uuid"].as_str()) {
                break;
            }
            next = row["parentUuid"]
                .as_str()
                .or_else(|| row["logicalParentUuid"].as_str())
                .and_then(|id| by_id.get(id).copied());
            let assistant = row["type"] == "assistant";
            let said = (assistant || row["type"] == "user").then(|| said(row, assistant));
            if let Some(Ok(Some(("message", _, origin, content)))) = said {
                let text = super::text(&content, "text");
                if !text.is_empty() {
                    turns.push(Turn { origin, text });
                }
            }
        }
        turns.reverse();
        turns
    }
}

type Message = (&'static str, bool, &'static str, Vec<Value>);

/// A prompt sent while a turn ran; the CLI writes it as an attachment row, not a user row.
fn queued(record: &Value) -> Option<Message> {
    let attachment = &record["attachment"];
    let content = match &attachment["prompt"] {
        Value::String(text) => vec![json!({"type": "text", "text": text})],
        Value::Array(blocks) => blocks.clone(),
        _ => return None,
    };
    if attachment["type"] != "queued_command"
        || attachment["commandMode"] != "prompt"
        || attachment["isMeta"] == true
        || record["isSidechain"] == true
    {
        return None;
    }
    let origin = if attachment["origin"]["kind"] == "human" {
        "user"
    } else {
        "unknown"
    };
    Some(("message", false, origin, content))
}

fn message(record: &Value) -> Result<Option<Message>> {
    if record["type"] == "attachment" {
        return Ok(queued(record));
    }
    let assistant = record["type"] == "assistant";
    if !(assistant || record["type"] == "user") || record["isSidechain"] == true {
        return Ok(None);
    }
    let said = said(record, assistant)?;
    Ok(said.filter(|_| record["isApiErrorMessage"] != true))
}

fn said(record: &Value, assistant: bool) -> Result<Option<Message>> {
    let blocks = match &record["message"]["content"] {
        Value::String(text) => vec![json!({"type": "text", "text": text})],
        Value::Array(blocks) => blocks.clone(),
        _ => return Err("message content must be text or an array".into()),
    };
    let has = |kind: &str| blocks.iter().any(|block| block["type"] == kind);
    if !assistant {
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
        Ok(Some(("message", false, origin, blocks)))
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
        Ok(Some(("message", true, "assistant", visible)))
    } else if let Some(question) = blocks
        .iter()
        .find(|block| block["type"] == "tool_use" && block["name"] == "AskUserQuestion")
    {
        let text = serde_json::to_string(&question["input"])?;
        Ok(Some((
            "question",
            true,
            "assistant",
            vec![json!({"type": "question", "text": text})],
        )))
    } else {
        Ok(None)
    }
}

fn decode(record: &Value) -> Result<Option<Event>> {
    let Some((kind, assistant, origin, content)) = message(record)? else {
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
