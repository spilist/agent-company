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
        window = (window * 8).min(LAST_WINDOW);
    }
}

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
        let mut owed: Vec<String> = Vec::new();
        while let Some((line, link)) = above.next() {
            if link.kind.as_deref() == Some("assistant") {
                owed.retain(|call| !line.contains(call.as_str()));
                continue;
            }
            let Some(row) = prompt_row(line, link) else {
                continue;
            };
            if archived(&row) {
                let id = row["uuid"].as_str().filter(|id| asked.contains(id));
                let typed = row["type"] != "attachment"
                    || above
                        .by_ref()
                        .filter_map(|(line, link)| prompt_row(line, link))
                        .find(opens)
                        .is_some_and(|opener| archived(&opener));
                if let Some(id) = id.filter(|_| typed && owed.is_empty()) {
                    replies.entry(id.to_owned()).or_insert(text);
                }
                break;
            }
            if opens(&row) {
                break;
            }
            if row["attachment"]["type"] == "queued_command" {
                let Some(call) = started_by(&row) else {
                    break;
                };
                owed.push(call);
            }
        }
    }
    replies
}

fn ancestors<'a>(
    rows: &'a [(&'a str, Link<'a>)],
    by_id: &'a HashMap<&str, usize>,
    link: &'a Link<'a>,
) -> impl Iterator<Item = (&'a str, &'a Link<'a>)> {
    let parent = |link: &'a Link<'a>| {
        let id = link.parent.as_deref().or(link.before_compaction.as_deref());
        id.and_then(|id| by_id.get(id))
            .map(|index| (rows[*index].0, &rows[*index].1))
    };
    std::iter::successors(parent(link), move |(_, link)| parent(link)).take(rows.len())
}

fn prompt_row(line: &str, link: &Link) -> Option<Value> {
    let kind = link.kind.as_deref();
    (matches!(kind, Some("user" | "attachment")) && link.tool_result.is_none())
        .then(|| serde_json::from_str(line).ok())
        .flatten()
}

fn started_by(row: &Value) -> Option<String> {
    let attachment = &row["attachment"];
    let notice = attachment["prompt"]
        .as_str()
        .filter(|_| attachment["commandMode"] == "task-notification")?;
    let (_, rest) = notice.split_once("<tool-use-id>")?;
    let (call, _) = rest.split_once("</tool-use-id>")?;
    (!call.is_empty()).then(|| format!(r#""id":"{call}""#))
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

fn archived(row: &Value) -> bool {
    matches!(message(row), Ok(Some(("message", false, ..))))
}

fn opens(row: &Value) -> bool {
    let tool_result = row["message"]["content"]
        .as_array()
        .is_some_and(|blocks| blocks.iter().all(|block| block["type"] == "tool_result"));
    row["type"] == "user"
        && !tool_result
        && row["isCompactSummary"] != true
        && (row["promptSource"].is_string() || row["isMeta"] != true)
}
