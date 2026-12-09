use super::{Agent, Base, Decoded, Event, Hook, Lineage, Marks, Result, Turn, Vars, required};
use rusqlite::{Connection, OpenFlags};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    path::{Path, PathBuf},
    time::Duration,
};

pub struct Codex;

#[derive(Deserialize)]
struct HistoryPosition {
    thread_id: String,
    end_ordinal_exclusive: u64,
    end_byte_offset: u64,
}

impl Agent for Codex {
    fn decode(&self, record: &Value) -> Result<Decoded> {
        let session = (record["type"] == "session_meta")
            .then(|| required(&record["payload"], "id").map(str::to_owned))
            .transpose()?;
        Ok(Decoded {
            session,
            event: decode(record)?,
            ordinal: record.get("ordinal").and_then(Value::as_u64),
            rollback: record["type"] == "event_msg"
                && record["payload"]["type"] == "thread_rolled_back",
        })
    }

    fn owns(&self, row: &Value) -> bool {
        let kind = row["type"].as_str();
        matches!(kind, Some("message" | "function_call" | "custom_tool_call"))
            && required(row, "id").is_ok()
    }

    /// Mixed provenance records both a person and automation.
    fn marks(&self, row: &Value) -> Marks {
        let origin = origin(row);
        Marks {
            person: matches!(origin, "user" | "mixed"),
            automated: matches!(origin, "harness" | "mixed"),
            ..Default::default()
        }
    }

    fn lineage(&self, path: &str, session: &str, first: Option<&Value>) -> Lineage {
        Lineage {
            rollout: rollout_id(path, session),
            base: base(first).map_err(|error| error.to_string()),
        }
    }

    fn hook(&self, pushed: &Value) -> Result<Option<Hook>> {
        super::pushed(pushed)
    }

    fn locate(&self, vars: &Vars, session: &str, _: Option<&str>) -> Result<PathBuf> {
        Ok(thread(vars, "rollout_path", session, 3)?.into())
    }

    fn checkout(&self, vars: &Vars, session: &str) -> Option<String> {
        thread(vars, "cwd", session, 3).ok()
    }

    fn session_kind(&self, vars: &Vars, session: &str, _: &super::Tail) -> &'static str {
        match thread(vars, "source", session, 5).as_deref() {
            Ok("cli") => "interactive",
            Ok(source) if source == "exec" || source.starts_with('{') => "headless",
            _ => "unknown",
        }
    }

    fn turns(&self, records: &[Value]) -> Vec<Turn> {
        let turn = |record: &Value| {
            let spoken = record["type"] == "response_item";
            let (kind, role, origin, content) =
                spoken.then(|| said(&record["payload"]))?.ok()??;
            let part = if role == "assistant" {
                "output_text"
            } else {
                "input_text"
            };
            let text = super::text(&content, part);
            let harness = [
                "<environment_context>",
                "<permissions instructions>",
                "<collaboration>",
            ];
            let shown = kind == "message"
                && !text.is_empty()
                && !matches!(origin, "harness" | "mixed")
                && (role == "assistant" || !harness.iter().any(|prefix| text.starts_with(prefix)));
            shown.then_some(Turn { origin, text })
        };
        records.iter().filter_map(turn).collect()
    }
}

fn thread(vars: &Vars, column: &str, session: &str, wait: u64) -> Result<String> {
    let home = match vars("CODEX_HOME") {
        Some(home) => PathBuf::from(home),
        None => PathBuf::from(vars("HOME").ok_or("HOME is unavailable")?).join(".codex"),
    };
    let state = home.join("state_5.sqlite");
    let threads = Connection::open_with_flags(state, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    threads.busy_timeout(Duration::from_secs(wait))?;
    let query = format!("SELECT {column} FROM threads WHERE id = ?1");
    Ok(threads.query_row(&query, [session], |row| row.get(0))?)
}

fn base(first: Option<&Value>) -> Result<Option<Base>> {
    let metadata = first
        .filter(|record| record["type"] == "session_meta")
        .map(|record| &record["payload"])
        .ok_or("a selected log must start with session_meta")?;
    if metadata["history_mode"] != "paginated" {
        return Err("conversation selection requires paginated Codex logs".into());
    }
    let parent: Option<HistoryPosition> = match metadata.get("history_base") {
        None | Some(Value::Null) => None,
        Some(value) => Some(serde_json::from_value(value.clone())?),
    };
    Ok(parent.map(|position| Base {
        rollout: position.thread_id,
        end_ordinal: position.end_ordinal_exclusive,
        end_byte: position.end_byte_offset,
    }))
}

fn rollout_id(path: &str, session: &str) -> Option<String> {
    let name = Path::new(path).file_name()?.to_str()?;
    let core = name.strip_prefix("rollout-")?.strip_suffix(".jsonl")?;
    let ids = core.get(19..)?.strip_prefix('-')?;
    let (owner, rollout) = ids.split_once('_').unwrap_or((ids, ids));
    (owner == session && !rollout.is_empty()).then(|| rollout.to_owned())
}

type Message<'a> = (&'static str, &'a str, &'static str, Vec<Value>);

fn message(record: &Value) -> Result<Option<Message<'_>>> {
    if record["type"] != "response_item" {
        return Ok(None);
    }
    let payload = &record["payload"];
    let kind = payload["type"].as_str().unwrap_or_default();
    if kind == "message" {
        if payload["channel"] == "analysis" || payload["phase"] == "analysis" {
            return Ok(None);
        }
        said(payload)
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
        Ok(Some((
            "question",
            "assistant",
            "assistant",
            vec![json!({"type": "question", "text": args})],
        )))
    } else {
        Ok(None)
    }
}

fn said(payload: &Value) -> Result<Option<Message<'_>>> {
    if payload["type"] != "message"
        || !matches!(payload["role"].as_str(), Some("user" | "assistant"))
    {
        return Ok(None);
    }
    let content = payload["content"]
        .as_array()
        .ok_or("message content must be an array")?
        .clone();
    Ok(Some((
        "message",
        required(payload, "role")?,
        origin(payload),
        content,
    )))
}

fn decode(record: &Value) -> Result<Option<Event>> {
    let Some((kind, role, origin, content)) = message(record)? else {
        return Ok(None);
    };
    let payload = &record["payload"];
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

fn origin(payload: &Value) -> &'static str {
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
