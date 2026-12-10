use super::{Event, Result, reader::history, view::fenced};
use crate::workspace::{
    attribute_all, delivery_mentions,
    origin::{self, Sender},
};
use serde::Serialize;
use std::path::Path;

#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct Statement {
    pub time: String,
    pub event: String,
    pub text: String,
    #[serde(skip)]
    pub snapshot: Option<String>,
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
    attribute(conversation, deliveries, session, sender)
}

/// Attribute the same archive snapshot the caller admitted under its read transaction.
pub(crate) fn statements_in(
    db: &rusqlite::Connection,
    deliveries: &Path,
    session: &str,
    sender: Sender,
) -> Result<Found> {
    let conversation = super::reader::history_in(db, session)?;
    attribute(conversation, deliveries, session, sender)
}

fn attribute(
    conversation: super::Conversation,
    deliveries: &Path,
    session: &str,
    sender: Sender,
) -> Result<Found> {
    let user = |entry: &&super::Entry| entry.event.role == "user" && entry.event.kind == "message";
    let entries: Vec<_> = conversation.entries.iter().filter(user).collect();
    let texts: Vec<String> = entries.iter().map(|entry| text(&entry.event)).collect();
    let (deliveries_read, mentions) = delivery_mentions(deliveries, session, &texts)?;
    let rows: Vec<origin::Row> = entries
        .iter()
        .zip(mentions)
        .map(|(entry, mentions)| {
            let read =
                |source: &super::Source| ac_agents::marks(source.agent.as_deref(), &entry.event);
            let owned = |marks: &ac_agents::Marks| *marks != Default::default();
            let marks = entry
                .sources
                .iter()
                .map(read)
                .find(owned)
                .unwrap_or_default();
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
        .zip(entries)
        .zip(texts)
        .filter(|((attributed, _), _)| *attributed == sender)
        .map(|((_, entry), text)| Statement {
            time: entry.event.timestamp.clone(),
            event: entry.event.id.clone(),
            text,
            snapshot: entry
                .sources
                .iter()
                .find(|s| s.agent.is_some())
                .map(|s| s.snapshot.clone()),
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
