use crate::{
    conversations::reader::instant,
    workspace::origin::{self, Claim, Sender},
};
use serde_json::Value;
use std::{collections::HashMap, fs, path::Path};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Basis {
    Automated(String),
    Withdrawn,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Record {
    pub id: Option<String>,
    pub text: String,
    pub second: Option<i64>,
    pub basis: Basis,
}

fn joined(content: &Value) -> Option<String> {
    match content {
        Value::String(text) => Some(text.clone()),
        Value::Array(blocks) => Some(
            blocks
                .iter()
                .filter(|block| block["type"] == "text")
                .filter_map(|block| block["text"].as_str())
                .collect::<Vec<_>>()
                .join("\n"),
        ),
        _ => None,
    }
}

fn second(row: &Value) -> Option<i64> {
    instant(row["timestamp"].as_str()?).map(|time| time.unix_timestamp())
}

fn unarchived(agent: &dyn ac_agents::Agent, row: &Value) -> Option<(String, Option<String>)> {
    let content = match row["type"].as_str()? {
        "user" => &row["message"]["content"],
        "attachment" if row["attachment"]["type"] == "queued_command" => {
            &row["attachment"]["prompt"]
        }
        _ => return None,
    };
    if row["isSidechain"] == true
        || !matches!(agent.decode(row), Ok(decoded) if decoded.event.is_none())
    {
        return None;
    }
    let text = joined(content)?;
    let marks = agent.marks(row);
    let marked = origin::marked(
        marks.automated,
        marks.meta,
        marks.summary,
        marks.sidechain,
        marks.headless,
    );
    if origin::sender_of(marks.person, marked, Claim::None) != Sender::Automated {
        return Some((text, None));
    }
    let kind = row["origin"]["kind"]
        .as_str()
        .or(row["attachment"]["origin"]["kind"].as_str());
    let label = if marks.meta {
        Some("meta")
    } else if marks.automated {
        Some(kind.unwrap_or("system"))
    } else {
        None
    };
    Some((text, label.map(str::to_owned)))
}

pub(super) fn read(provider: &str, log: &Path) -> Vec<Record> {
    let Some(agent) = (provider == "claude")
        .then(|| ac_agents::agent(provider))
        .flatten()
    else {
        return Vec::new();
    };
    let Ok(bytes) = fs::read(log) else {
        return Vec::new();
    };
    let mut records = Vec::new();
    let mut withdrawn: Vec<(usize, Record)> = Vec::new();
    let mut delivered: Vec<(usize, String)> = Vec::new();
    let mut absorbed: HashMap<String, Option<i64>> = HashMap::new();
    let mut enqueued: Option<(String, Option<i64>)> = None;
    for (position, line) in bytes.split(|&byte| byte == b'\n').enumerate() {
        let Ok(row) = serde_json::from_slice::<Value>(line) else {
            continue;
        };
        if row["type"] == "queue-operation" {
            let content = row["content"].as_str();
            let previous = enqueued.take();
            match row["operation"].as_str() {
                Some("enqueue") => enqueued = content.map(|text| (text.to_owned(), second(&row))),
                Some("remove") => {
                    if let Some(id) = row["deliveryId"].as_str() {
                        absorbed.insert(id.to_owned(), second(&row));
                    }
                }
                Some("popAll") => {
                    if let Some((text, at)) =
                        previous.filter(|(text, _)| Some(text.as_str()) == content)
                    {
                        let basis = Basis::Withdrawn;
                        withdrawn.push((
                            position,
                            Record {
                                id: None,
                                text,
                                second: at,
                                basis,
                            },
                        ));
                    }
                }
                _ => {}
            }
        } else if let Some((text, label)) = unarchived(agent, &row) {
            delivered.push((position, text.clone()));
            let Some(label) = label else { continue };
            let second = row["attachment"]["delivery_id"]
                .as_str()
                .and_then(|id| absorbed.get(id).copied())
                .unwrap_or_else(|| second(&row));
            let basis = Basis::Automated(label);
            let id = row["uuid"].as_str().map(str::to_owned);
            records.push((
                position,
                Record {
                    id,
                    text,
                    second,
                    basis,
                },
            ));
        }
    }
    withdrawn.retain(|(at, record)| {
        !delivered
            .iter()
            .any(|(position, text)| position > at && *text == record.text)
    });
    records.extend(withdrawn);
    records.sort_by_key(|(position, _)| *position);
    records.into_iter().map(|(_, record)| record).collect()
}
