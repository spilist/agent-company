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
    /// Time of the newest archived user message of any sender: what the archive holds of this
    /// session, so inputs captured after it have not been imported.
    pub archived_through: Option<String>,
}

/// The archived user messages of `session` attributed to `sender`, in archive order, rewound
/// branches included; `deliveries` is the workspace store whose delivery table is consulted.
pub fn statements(root: &Path, deliveries: &Path, session: &str, sender: Sender) -> Result<Found> {
    let conversation = history(root, session, None)?;
    let user = |entry: &&super::Entry| entry.event.role == "user" && entry.event.kind == "message";
    let entries: Vec<_> = conversation.entries.iter().filter(user).collect();
    let events: Vec<&Event> = entries.iter().map(|entry| &entry.event).collect();
    let texts: Vec<String> = events.iter().map(|event| text(event)).collect();
    let archived_through = events.iter().map(|event| event.timestamp.clone()).max();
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
        archived_through,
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
