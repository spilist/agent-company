use super::{Agent, Base, Decoded, Event, Lineage, Located, Marks, Result, Turn, Vars, required};
use rusqlite::{Connection, OpenFlags};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    ffi::{OsStr, OsString},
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

const INTERACTIVE: &str =
    "codex --no-daemon --no-alt-screen --dangerously-bypass-approvals-and-sandbox -c";
const TITLE: &str = r#"tui.terminal_title=["spinner","run-state","thread-id"]"#;

impl Agent for Codex {
    fn pre_tool_context(&self) -> bool {
        true
    }

    fn hook_settings(&self) -> &'static str {
        ".codex/hooks.json"
    }
    fn trust_config(&self, home: &std::path::Path) -> crate::Result<std::path::PathBuf> {
        crate::trust::codex_config(home)
    }
    fn trust_present(&self, home: &std::path::Path, slot: &std::path::Path) -> crate::Result<bool> {
        crate::trust::codex_present(home, slot)
    }
    fn trust_add(&self, home: &std::path::Path, slot: &std::path::Path) -> crate::Result<()> {
        crate::trust::codex_add(home, slot)
    }
    fn trust_remove(&self, home: &std::path::Path, slot: &std::path::Path) -> crate::Result<bool> {
        crate::trust::codex_remove(home, slot)
    }

    fn interactive(&self, tree: &Path, prompt: &Path) -> super::Start {
        let mut argv: Vec<OsString> = INTERACTIVE.split(' ').map(Into::into).collect();
        argv.extend([TITLE.into(), super::told(prompt)]);
        super::Start {
            cwd: tree.parent().unwrap_or(tree).into(),
            argv,
            env: &["CODEX_HOME"],
        }
    }

    fn trust_prompt(&self, screen: &str) -> bool {
        let screen = screen.to_lowercase();
        screen.contains("trust this folder?")
    }

    fn exit(&self) -> &'static str {
        "/exit"
    }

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

    fn locate(&self, vars: &Vars, session: &str, _: Option<&str>) -> Located {
        let kind = |source: String| match source.as_str() {
            "cli" => "interactive",
            source if source == "exec" || source.starts_with('{') => "headless",
            _ => "unknown",
        };
        let [path, checkout, source] = thread(vars, session).unwrap_or_default();
        Located {
            path: path.map(Into::into),
            checkout,
            kind: source.map(kind),
        }
    }

    fn turns(&self, records: &[Value]) -> (Vec<Turn>, Option<&'static str>) {
        let mut turns = Vec::new();
        let mut feedback = String::new();
        let mut working = None;
        for record in records {
            if let Some(said) = stop_feedback(record) {
                feedback.push_str(&said);
                continue;
            }
            let Ok(Some((kind, role, origin, content))) = message(record) else {
                continue;
            };
            let turn =
                record["payload"]["internal_chat_message_metadata_passthrough"]["turn_id"].as_str();
            let queued = role == "user" && turn.is_some() && turn == working;
            if role == "assistant" {
                working = turn;
            }
            let part = if role == "assistant" {
                "output_text"
            } else {
                "input_text"
            };
            let text = super::text(&content, part);
            if kind != "message" || text.is_empty() || matches!(origin, "harness" | "mixed") {
                continue;
            }
            let mut said = std::mem::take(&mut feedback);
            if origin != "assistant" {
                said.clear();
            }
            turns.push(Turn {
                origin,
                text,
                at: record["timestamp"].as_str().map(str::to_owned),
                feedback: said,
                queued,
            });
        }
        (turns, None)
    }
}

/// The message Codex writes for itself when a Stop hook blocks.
fn stop_feedback(record: &Value) -> Option<String> {
    let payload = &record["payload"];
    let text = super::text(payload["content"].as_array()?, "input_text");
    (record["type"] == "response_item"
        && payload["role"] == "user"
        && origin(payload) == "harness"
        && text.starts_with("<hook_prompt hook_run_id=\"stop:"))
    .then_some(text)
}

pub fn codex_state(vars: &Vars) -> Result<Connection> {
    let var = |name: &str| vars.get(OsStr::new(name));
    let home = match var("CODEX_HOME") {
        Some(home) => PathBuf::from(home),
        None => PathBuf::from(var("HOME").ok_or("HOME is unavailable")?).join(".codex"),
    };
    let state = home.join("state_5.sqlite");
    let threads = Connection::open_with_flags(state, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    threads.busy_timeout(Duration::from_secs(3))?;
    Ok(threads)
}

fn thread(vars: &Vars, session: &str) -> Result<[Option<String>; 3]> {
    let threads = codex_state(vars)?;
    let read = |columns: &str| {
        let query = format!("SELECT {columns} FROM threads WHERE id = ?1");
        let texts = |row: &rusqlite::Row| Ok([0, 1, 2].map(|index| row.get(index).ok().flatten()));
        threads.query_row(&query, [session], texts)
    };
    let all = read("rollout_path, cwd, source");
    threads.busy_timeout(Duration::ZERO)?;
    let one = |column: &str| read(&format!("{column}, NULL, NULL")).ok()?[0].take();
    Ok(all.unwrap_or_else(|_| ["rollout_path", "cwd", "source"].map(one)))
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
    if kind == "message"
        && matches!(payload["role"].as_str(), Some("user" | "assistant"))
        && payload["channel"] != "analysis"
        && payload["phase"] != "analysis"
    {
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
