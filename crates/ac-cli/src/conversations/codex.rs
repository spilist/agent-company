use super::{Event, Result};
pub use crate::storage::digest;
use serde_json::{Value, json};
use std::{fs::File, io::Read, path::Path};

pub struct Snapshot {
    pub path: String,
    pub digest: String,
    pub bytes: Vec<u8>,
    pub consumed: usize,
    pub records: Vec<RecordPosition>,
    pub session: String,
    pub metadata: Option<Value>,
    pub events: Vec<(usize, Event)>,
}

pub struct RecordPosition {
    pub ordinal: Option<u64>,
    pub end: usize,
    pub rollback: bool,
}

/// What one complete source record contributes to its snapshot.
pub struct Parsed {
    pub session: Option<String>,
    pub event: Option<Event>,
    pub rollback: bool,
}

impl Snapshot {
    pub fn read(path: &Path) -> Result<Self> {
        Self::read_with(path, "Codex log", |record| {
            let session = (record["type"] == "session_meta")
                .then(|| required(&record["payload"], "id").map(str::to_owned))
                .transpose()?;
            Ok(Parsed {
                session,
                event: decode(record)?,
                rollback: record["type"] == "event_msg"
                    && record["payload"]["type"] == "thread_rolled_back",
            })
        })
    }

    /// Reads a stable JSONL snapshot; `parse` supplies the provider's identity and events.
    pub fn read_with(
        path: &Path,
        name: &str,
        parse: impl Fn(&Value) -> Result<Parsed>,
    ) -> Result<Self> {
        let mut source = File::open(path)?;
        let before = source.metadata()?;
        if !before.is_file() {
            return Err(format!("a {name} must be a regular file").into());
        }
        let mut bytes = Vec::new();
        source.read_to_end(&mut bytes)?;
        let after = source.metadata()?;
        if before.len() != after.len() || before.modified()? != after.modified()? {
            return Err(format!(
                "{} changed while reading; retry the same source",
                path.display()
            )
            .into());
        }
        let mut session = None;
        let mut consumed = 0;
        let mut records = Vec::new();
        let mut metadata = None;
        let mut events = Vec::new();
        for (index, line) in bytes.split_inclusive(|byte| *byte == b'\n').enumerate() {
            if !line.ends_with(b"\n") {
                break;
            }
            let record: Value = match serde_json::from_slice(line) {
                Ok(value) => value,
                Err(error) => {
                    return Err(
                        format!("{}:{}: invalid JSON: {error}", path.display(), index + 1).into(),
                    );
                }
            };
            let parsed = parse(&record)
                .map_err(|error| format!("{}:{}: {error}", path.display(), index + 1))?;
            if let Some(id) = parsed.session {
                if session.as_ref().is_some_and(|previous| *previous != id) {
                    return Err(format!("a {name} must contain only one session identity").into());
                }
                session = Some(id);
            }
            if index == 0 && record["type"] == "session_meta" {
                metadata = Some(record["payload"].clone());
            }
            if let Some(event) = parsed.event {
                events.push((index + 1, event));
            }
            consumed += line.len();
            records.push(RecordPosition {
                ordinal: record.get("ordinal").and_then(Value::as_u64),
                end: consumed,
                rollback: parsed.rollback,
            });
        }
        let session =
            session.ok_or_else(|| format!("{name} has no complete session identity record"))?;
        Ok(Self {
            path: path.canonicalize()?.to_string_lossy().into_owned(),
            digest: digest(&bytes),
            bytes,
            consumed,
            records,
            session,
            metadata,
            events,
        })
    }
}

pub(super) fn required<'a>(object: &'a Value, name: &str) -> Result<&'a str> {
    object[name]
        .as_str()
        .filter(|text| !text.is_empty())
        .ok_or_else(|| format!("missing or empty {name}").into())
}

pub(crate) fn decode(record: &Value) -> Result<Option<Event>> {
    if record["type"] != "response_item" {
        return Ok(None);
    }
    let payload = &record["payload"];
    let kind = payload["type"].as_str().unwrap_or_default();
    let (kind, role, origin, content) = if kind == "message"
        && matches!(payload["role"].as_str(), Some("user" | "assistant"))
        && payload["channel"] != "analysis"
        && payload["phase"] != "analysis"
    {
        let content = payload["content"]
            .as_array()
            .ok_or("message content must be an array")?
            .clone();
        (
            "message",
            required(payload, "role")?,
            origin(payload),
            content,
        )
    } else if matches!(kind, "function_call" | "custom_tool_call")
        && matches!(
            payload["name"].as_str(),
            Some("request_user_input" | "request_user_input_async")
        )
    {
        let args = payload
            .get("arguments")
            .or_else(|| payload.get("input"))
            .and_then(Value::as_str)
            .ok_or("question call must contain its original arguments")?;
        (
            "question",
            "assistant",
            "assistant",
            vec![json!({"type": "question", "text": args})],
        )
    } else {
        return Ok(None);
    };
    Ok(Some(Event {
        id: required(payload, "id")?.into(),
        timestamp: required(record, "timestamp")?.into(),
        kind: kind.into(),
        role: role.into(),
        origin: origin.into(),
        content,
        record: json!({"timestamp": record["timestamp"], "payload": payload}),
    }))
}

/// Codex provenance was reduced to the event's origin at import; mixed provenance records both.
pub(super) fn marks(event: &Event) -> super::statements::Marks {
    super::statements::Marks {
        person: matches!(event.origin.as_str(), "user" | "mixed"),
        automated: matches!(event.origin.as_str(), "harness" | "mixed"),
        ..Default::default()
    }
}

pub(super) fn origin(payload: &Value) -> &'static str {
    if payload["role"] == "assistant" {
        return "assistant";
    }
    let Some(metadata) =
        payload["internal_chat_message_metadata_passthrough"]["content_item_metadata"]
            .as_array()
            .filter(|items| !items.is_empty())
    else {
        return "unknown";
    };
    if metadata
        .iter()
        .all(|item| item["provenance"]["type"] == "user")
    {
        "user"
    } else if metadata
        .iter()
        .all(|item| item["provenance"]["type"] == "harness")
    {
        "harness"
    } else {
        "mixed"
    }
}
