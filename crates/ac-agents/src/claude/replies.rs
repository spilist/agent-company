//! Which prompt a reply answered, read from the parent links of a transcript.

use super::message;
use serde::{Deserialize, de::IgnoredAny};
use serde_json::Value;
use std::{
    borrow::Cow,
    collections::{HashMap, HashSet},
    fs::File,
    io::{self, Read, Seek, SeekFrom},
};

const FIRST_WINDOW: u64 = 4 << 20;
/// Prompts further back than this from the end of a transcript get no reply.
const LAST_WINDOW: u64 = 64 << 20;

#[derive(Deserialize)]
struct Link<'a> {
    #[serde(borrow)]
    uuid: Option<Cow<'a, str>>,
    #[serde(borrow, rename = "parentUuid")]
    parent: Option<Cow<'a, str>>,
    #[serde(borrow, rename = "logicalParentUuid")]
    before_compaction: Option<Cow<'a, str>>,
    #[serde(borrow, rename = "type")]
    kind: Option<Cow<'a, str>>,
    /// Only the result of a tool call carries it; such a row is never a prompt.
    #[serde(rename = "sourceToolAssistantUUID")]
    tool_result: Option<IgnoredAny>,
}

pub(super) fn read(
    mut log: &File,
    length: u64,
    asked: &[&str],
) -> io::Result<HashMap<String, String>> {
    if asked.is_empty() {
        return Ok(HashMap::new());
    }
    let asked: HashSet<&str> = asked.iter().copied().collect();
    let mut window = FIRST_WINDOW;
    loop {
        let start = length.saturating_sub(window);
        log.seek(SeekFrom::Start(start))?;
        let mut bytes = Vec::new();
        log.take(length - start).read_to_end(&mut bytes)?;
        let whole_lines = bytes
            .split(|byte| *byte == b'\n')
            .skip(usize::from(start > 0));
        let rows: Vec<(&str, Link)> = whole_lines
            .filter_map(|line| {
                let line = std::str::from_utf8(line).ok()?;
                Some((line, serde_json::from_str(line).ok()?))
            })
            .collect();
        let present = rows
            .iter()
            .filter(|(_, link)| link.uuid.as_deref().is_some_and(|id| asked.contains(id)))
            .count();
        if present >= asked.len() || start == 0 || window >= LAST_WINDOW {
            return Ok(pair(&rows, &asked));
        }
        window *= 8;
    }
}

/// Gives each asked prompt the first closing text whose nearest archived prompt it is.
fn pair(rows: &[(&str, Link)], asked: &HashSet<&str>) -> HashMap<String, String> {
    let by_id: HashMap<&str, usize> = rows
        .iter()
        .enumerate()
        .filter_map(|(index, (_, link))| Some((link.uuid.as_deref()?, index)))
        .collect();
    let mut replies = HashMap::new();
    let Some(oldest) = asked.iter().filter_map(|id| by_id.get(id)).min() else {
        return replies;
    };
    for (line, link) in &rows[*oldest..] {
        if !line.contains(r#""stop_reason":"end_turn""#) {
            continue;
        }
        let Some(text) = closing(line) else {
            continue;
        };
        let mut above = ancestors(rows, &by_id, link);
        while let Some(row) = above.next() {
            if archived(&row) {
                let id = row["uuid"].as_str().filter(|id| asked.contains(id));
                // A prompt that joined a running turn is answered only if a person opened it.
                let typed = row["type"] != "attachment"
                    || above.find(opens).is_some_and(|opener| archived(&opener));
                if let Some(id) = id.filter(|_| typed) {
                    replies.entry(id.to_owned()).or_insert(text);
                }
                break;
            }
            if opens(&row) {
                break;
            }
        }
    }
    replies
}

/// The user and attachment rows above `link`, nearest first; no other row can open or join a turn.
/// The walk ends where a parent is not among the rows.
fn ancestors<'a>(
    rows: &'a [(&str, Link)],
    by_id: &'a HashMap<&str, usize>,
    link: &'a Link,
) -> impl Iterator<Item = Value> + 'a {
    let parent = |link: &'a Link| {
        let id = link.parent.as_deref().or(link.before_compaction.as_deref());
        id.and_then(|id| by_id.get(id)).map(|index| &rows[*index])
    };
    std::iter::successors(parent(link), move |(_, link)| parent(link))
        .take(rows.len())
        .filter(|(_, link)| {
            matches!(link.kind.as_deref(), Some("user" | "attachment"))
                && link.tool_result.is_none()
        })
        .filter_map(|(line, _)| serde_json::from_str(line).ok())
}

fn closing(line: &str) -> Option<String> {
    let row: Value = serde_json::from_str(line).ok()?;
    if row["type"] != "assistant" || row["message"]["stop_reason"] != "end_turn" {
        return None;
    }
    let (kind, _, _, content) = message(&row).ok()??;
    let text = super::super::text(&content, "text");
    (kind == "message" && !text.trim().is_empty()).then_some(text)
}

/// A prompt the archive keeps as a user message.
fn archived(row: &Value) -> bool {
    matches!(message(row), Ok(Some(("message", false, ..))))
}

/// Whether a row starts a turn: a prompt, or a notification the CLI submitted by itself.
fn opens(row: &Value) -> bool {
    let tool_result = row["message"]["content"]
        .as_array()
        .is_some_and(|blocks| blocks.iter().all(|block| block["type"] == "tool_result"));
    row["type"] == "user"
        && !tool_result
        && row["isCompactSummary"] != true
        && (row["promptSource"].is_string() || row["isMeta"] != true)
}
