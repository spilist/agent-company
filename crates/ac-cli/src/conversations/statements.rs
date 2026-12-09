use super::{Event, Result, claude, codex, reader::history, view::fenced};
use crate::workspace::{
    attribute_all, delivery_mentions,
    origin::{self, Sender},
};
use serde::Serialize;
use std::path::Path;

/// The origin fields a provider row carries; the generated rule decides what they mean.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Marks {
    pub person: bool,
    pub automated: bool,
    pub meta: bool,
    pub summary: bool,
    pub sidechain: bool,
    pub headless: bool,
}

#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct Statement {
    pub time: String,
    pub event: String,
    pub text: String,
}

fn text(event: &Event) -> String {
    let parts: Vec<&str> = event
        .content
        .iter()
        .filter_map(|part| part["text"].as_str())
        .collect();
    parts.join("\n")
}

/// What one read found, and whether a delivery table was available to it.
#[derive(Debug)]
pub struct Found {
    pub statements: Vec<Statement>,
    pub deliveries_read: bool,
}

/// The archived user messages of `session` attributed to `sender`, in archive order, rewound
/// branches included; `deliveries` is the workspace store whose delivery table is consulted.
pub fn statements(root: &Path, deliveries: &Path, session: &str, sender: Sender) -> Result<Found> {
    let conversation = history(root, session, None)?;
    let events: Vec<&Event> = conversation
        .entries
        .iter()
        .map(|entry| &entry.event)
        .filter(|event| event.role == "user" && event.kind == "message")
        .collect();
    let texts: Vec<String> = events.iter().map(|event| text(event)).collect();
    let (deliveries_read, mentions) = delivery_mentions(deliveries, session, &texts)?;
    let rows: Vec<origin::Row> = events
        .iter()
        .zip(mentions)
        .map(|(event, mentions)| {
            let marks = claude::row(event).map_or_else(|| codex::marks(event), claude::marks);
            origin::Row {
                person: marks.person,
                marked: origin::marked(
                    marks.automated,
                    marks.meta,
                    marks.summary,
                    marks.sidechain,
                    marks.headless,
                ),
                mentions,
            }
        })
        .collect();
    let statements = attribute_all(&rows)
        .into_iter()
        .zip(events)
        .zip(texts)
        .filter(|((attributed, _), _)| *attributed == sender)
        .map(|((_, event), text)| Statement {
            time: event.timestamp.clone(),
            event: event.id.clone(),
            text,
        })
        .collect();
    Ok(Found {
        statements,
        deliveries_read,
    })
}

pub fn plain(statements: &[Statement]) -> String {
    statements
        .iter()
        .map(|statement| {
            format!(
                "## {} {}\n\n{}",
                statement.time,
                statement.event,
                fenced("text", &statement.text)
            )
        })
        .collect()
}

#[cfg(test)]
mod tests;
