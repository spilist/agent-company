use super::{
    Agent, Decoded, Event, Lineage, Located, Marks, ReceiptRow, Result, Turn, Vars, required,
};
use serde_json::{Value, json};
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
};

pub struct Claude;

impl Agent for Claude {
    fn hook_settings(&self) -> &'static str {
        ".claude/settings.json"
    }
    fn hook_project(&self) -> Option<PathBuf> {
        std::env::var_os("CLAUDE_PROJECT_DIR").map(PathBuf::from)
    }
    fn trust_config(&self, home: &std::path::Path) -> crate::Result<std::path::PathBuf> {
        crate::trust::claude_config(home)
    }
    fn trust_present(&self, home: &std::path::Path, slot: &std::path::Path) -> crate::Result<bool> {
        crate::trust::claude_present(home, slot)
    }
    fn trust_add(&self, home: &std::path::Path, slot: &std::path::Path) -> crate::Result<()> {
        crate::trust::claude_add(home, slot)
    }
    fn trust_remove(&self, home: &std::path::Path, slot: &std::path::Path) -> crate::Result<bool> {
        crate::trust::claude_remove(home, slot)
    }

    fn interactive(&self, tree: &Path, prompt: &Path) -> super::Start {
        let head = ["claude", "--dangerously-skip-permissions"].map(Into::into);
        super::Start {
            cwd: tree.into(),
            argv: head.into_iter().chain([super::told(prompt)]).collect(),
            env: &["CLAUDE_CONFIG_DIR"],
        }
    }

    fn trust_prompt(&self, screen: &str) -> bool {
        let screen = screen.to_lowercase();
        (screen.contains("yes, i trust this folder")
            || screen.contains("trust the files in this folder"))
            && screen.contains("no, exit")
    }

    fn exit(&self) -> &'static str {
        "/exit"
    }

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

    fn limit(&self) -> Option<u64> {
        Some(10_000)
    }

    fn locate(&self, _: &Vars, _: &str, transcript: Option<&str>) -> Located {
        Located {
            path: transcript.map(PathBuf::from),
            ..Default::default()
        }
    }

    fn command_surface(&self, text: &str) -> Option<String> {
        command(text)
    }

    fn unarchived_receipt_rows(&self, log: &[u8]) -> Vec<ReceiptRow> {
        unarchived_receipt_rows(self, log)
    }

    /// Follows parent links from the last main-thread record, so rewound branches are excluded.
    /// Records whose ancestry leaves the given records are not reached.
    fn turns(&self, records: &[Value]) -> (Vec<Turn>, Option<&'static str>) {
        let by_id: HashMap<&str, &Value> = records
            .iter()
            .filter_map(|row| Some((row["uuid"].as_str()?, row)))
            .collect();
        let mut next = records
            .iter()
            .rev()
            .find(|row| row["uuid"].is_string() && row["isSidechain"] != true);
        let mut seen = HashSet::new();
        let mut turns: Vec<Turn> = Vec::new();
        while let Some(row) = next {
            if !seen.insert(row["uuid"].as_str()) {
                break;
            }
            next = row["parentUuid"]
                .as_str()
                .or_else(|| row["logicalParentUuid"].as_str())
                .and_then(|id| by_id.get(id).copied());
            if let Some(said) = stop_feedback(row) {
                if let Some(turn) = turns.last_mut() {
                    turn.feedback.push_str(said);
                }
            } else if let Ok(Some(("message", _, origin, content))) = message(row) {
                let text = super::text(&content, "text");
                if !text.is_empty() {
                    turns.push(Turn {
                        origin,
                        text,
                        at: row["timestamp"].as_str().map(str::to_owned),
                        feedback: String::new(),
                        queued: row["type"] == "attachment",
                    });
                }
            }
        }
        turns.reverse();
        // Notifications can fill the tail after the person's last prompt; the terminal entry
        // point still shows how the session was started.
        let terminal = |row: &Value| {
            row["isSidechain"] != true
                && (row["origin"]["kind"] == "human" || row["entrypoint"] == "cli")
        };
        let kind = if records.iter().any(terminal) {
            Some("interactive")
        } else {
            let prompted = turns.iter().any(|turn| turn.origin != "assistant");
            prompted.then_some("headless")
        };
        (turns, kind)
    }
}

fn stop_feedback(row: &Value) -> Option<&str> {
    let text = row["message"]["content"].as_str()?;
    let stop = match row["hookFeedback"]["event"].as_str() {
        Some(event) => event == "Stop",
        None => text.starts_with("Stop hook feedback:"),
    };
    (row["type"] == "user" && row["isMeta"] == true && stop).then_some(text)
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
    let blocks = match &record["message"]["content"] {
        Value::String(text) => vec![json!({"type": "text", "text": text})],
        Value::Array(blocks) => blocks.clone(),
        _ => return Err("message content must be text or an array".into()),
    };
    let has = |kind: &str| blocks.iter().any(|block| block["type"] == kind);
    if record["isApiErrorMessage"] == true {
        return Ok(None);
    }
    if !assistant {
        // Tool results travel as user-role rows; like Codex tool outputs they are not messages.
        if blocks.iter().all(|block| block["type"] == "tool_result") {
            return Ok(None);
        }
        // Only a row the CLI marks as a submitted prompt is received. Rows it wrote itself (meta,
        // command, interrupt, compaction-summary, teammate and notification rows) carry no such
        // mark in some versions, so absence of the mark cannot be read as a person's prompt.
        // A skill invoked by a slash command has no prompt source; its own human origin is its
        // mark. The turn's origin is not one: summaries and command output carry it too.
        let human = record["origin"]["kind"] == "human";
        let submitted = match record["promptSource"].as_str() {
            None => human,
            Some(source) => source != "system",
        };
        if record["isMeta"] == true || record["isCompactSummary"] == true || !submitted {
            return Ok(None);
        }
        let origin = if human { "user" } else { "unknown" };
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

fn command(text: &str) -> Option<String> {
    let (message, rest) = match text.strip_prefix("<command-message>") {
        Some(tag) => {
            let (message, rest) = tag.split_once("</command-message>")?;
            (Some(message), rest.trim_start())
        }
        None => (None, text),
    };
    let (name, rest) = rest
        .strip_prefix("<command-name>/")?
        .split_once("</command-name>")?;
    if name.is_empty()
        || name.contains(['<', '>'])
        || name.contains(char::is_whitespace)
        || message.is_some_and(|message| message != name)
    {
        return None;
    }
    let rest = rest.trim();
    let args = if rest.is_empty() {
        ""
    } else {
        rest.strip_prefix("<command-args>")?
            .strip_suffix("</command-args>")?
    };
    if args.contains("</command-args>") {
        return None;
    }
    Some(if args.is_empty() {
        format!("/{name}")
    } else {
        format!("/{name} {args}")
    })
}

fn delivered(
    claude: &Claude,
    row: &Value,
    absorbed: &HashMap<String, String>,
) -> Option<ReceiptRow> {
    let content = match row["type"].as_str()? {
        "user" => &row["message"]["content"],
        "attachment" if row["attachment"]["type"] == "queued_command" => {
            &row["attachment"]["prompt"]
        }
        _ => return None,
    };
    if row["isSidechain"] == true
        || !matches!(claude.decode(row), Ok(decoded) if decoded.event.is_none())
    {
        return None;
    }
    let text = match content {
        Value::String(text) => text.clone(),
        Value::Array(blocks) => blocks
            .iter()
            .filter(|block| block["type"] == "text")
            .filter_map(|block| block["text"].as_str())
            .collect::<Vec<_>>()
            .join("\n"),
        _ => return None,
    };
    let delivered_at = row["attachment"]["delivery_id"]
        .as_str()
        .and_then(|id| absorbed.get(id))
        .or(row["timestamp"].as_str().map(str::to_owned).as_ref())
        .cloned();
    let origin_kind = row["origin"]["kind"]
        .as_str()
        .or(row["attachment"]["origin"]["kind"].as_str())
        .map(str::to_owned);
    Some(ReceiptRow::Delivered {
        id: row["uuid"].as_str().map(str::to_owned),
        text,
        delivered_at,
        marks: claude.marks(row),
        origin_kind,
    })
}

fn unarchived_receipt_rows(claude: &Claude, log: &[u8]) -> Vec<ReceiptRow> {
    let mut rows = Vec::new();
    let mut absorbed: HashMap<String, String> = HashMap::new();
    let mut enqueued: Option<(String, Option<String>)> = None;
    for line in log.split(|&byte| byte == b'\n') {
        let Ok(row) = serde_json::from_slice::<Value>(line) else {
            continue;
        };
        if row["type"] != "queue-operation" {
            rows.extend(delivered(claude, &row, &absorbed));
            continue;
        }
        let content = row["content"].as_str();
        let at = row["timestamp"].as_str().map(str::to_owned);
        let previous = enqueued.take();
        match row["operation"].as_str() {
            Some("enqueue") => enqueued = content.map(|text| (text.to_owned(), at)),
            Some("remove") => {
                if let (Some(id), Some(at)) = (row["deliveryId"].as_str(), at) {
                    absorbed.insert(id.to_owned(), at);
                }
            }
            Some("popAll") => {
                if let Some((text, queued_at)) =
                    previous.filter(|(text, _)| Some(text.as_str()) == content)
                {
                    rows.push(ReceiptRow::Withdrawn { text, queued_at });
                }
            }
            _ => {}
        }
    }
    let redelivered = |index: usize, text: &str| {
        rows[index + 1..]
            .iter()
            .any(|row| matches!(row, ReceiptRow::Delivered { text: later, .. } if later == text))
    };
    let keep: Vec<bool> = rows
        .iter()
        .enumerate()
        .map(|(index, row)| match row {
            ReceiptRow::Withdrawn { text, .. } => !redelivered(index, text),
            ReceiptRow::Delivered { .. } => true,
        })
        .collect();
    rows.into_iter()
        .zip(keep)
        .filter_map(|(row, keep)| keep.then_some(row))
        .collect()
}
