use super::{Event, Result, reader::history, view::fenced};
use crate::workspace::{
    attribute_all, delivery_mentions,
    origin::{self, Sender},
};
use serde::Serialize;
use std::path::Path;

mod fresh;

pub use fresh::{read_fresh, status, warnings};

#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct Statement {
    pub time: String,
    pub event: String,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArchivedUser {
    pub event: String,
    pub time: String,
    pub text: String,
    pub sender: Sender,
    sources: Vec<(String, String)>,
}

pub(super) fn text(event: &Event) -> String {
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
    pub archived_through: Option<String>,
    pub archived_users: Vec<ArchivedUser>,
}

/// The archived user messages of `session` attributed to `sender`, in archive order, rewound
/// branches included; `deliveries` is the workspace store whose delivery table is consulted.
pub fn statements(root: &Path, deliveries: &Path, session: &str, sender: Sender) -> Result<Found> {
    let conversation = history(root, session, None)?;
    let user = |entry: &&super::Entry| entry.event.role == "user" && entry.event.kind == "message";
    let entries: Vec<_> = conversation.entries.iter().filter(user).collect();
    let events: Vec<&Event> = entries.iter().map(|entry| &entry.event).collect();
    let texts: Vec<String> = events.iter().map(|event| text(event)).collect();
    // The latest instant, not the last row or the greatest string: offsets and fractions differ.
    let archived_through = events
        .iter()
        .enumerate()
        .max_by(|(left_at, left), (right_at, right)| {
            super::reader::instant(&left.timestamp)
                .cmp(&super::reader::instant(&right.timestamp))
                .then(left_at.cmp(right_at))
        })
        .map(|(_, event)| event.timestamp.clone());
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
    let attributed = attribute_all(&rows);
    let archived_users = entries
        .iter()
        .zip(&texts)
        .zip(&attributed)
        .map(|((entry, text), sender)| ArchivedUser {
            sources: entry
                .sources
                .iter()
                .filter_map(|source| Some((source.agent.clone()?, source.path.clone()?)))
                .collect(),
            event: entry.event.id.clone(),
            time: entry.event.timestamp.clone(),
            text: text.clone(),
            sender: *sender,
        })
        .collect();
    let statements = attributed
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
        archived_users,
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
