use crate::{
    storage,
    workspace::{
        Result,
        origin::{Mention, standing},
    },
};
use rusqlite::OptionalExtension;
use std::path::Path;

/// The words every delivery notification starts with, followed by the delivery identity.
pub const NOTICE: &str = "Agent Company delivery";

/// The identities a text names; providers wrap pasted text and connectors collapse whitespace,
/// so only the word sequence is matched.
pub fn named(text: &str) -> Vec<String> {
    let words: Vec<&str> = text.split_whitespace().collect();
    let notice: Vec<&str> = NOTICE.split(' ').collect();
    let mut found = Vec::new();
    for window in words.windows(notice.len() + 1) {
        let (identity, lead) = window.split_last().expect("window is not empty");
        let end = identity
            .find(|c: char| !(c.is_ascii_alphanumeric() || c == '-' || c == '_'))
            .unwrap_or(identity.len());
        let identity = &identity[..end];
        if lead == notice.as_slice() && !identity.is_empty() && !found.iter().any(|f| f == identity)
        {
            found.push(identity.to_owned());
        }
    }
    found
}

/// Whether the store at `root` has a delivery table, and what it records about each delivery the
/// texts name, relative to the provider `session`; the conversation archive's one read of the
/// workspace store.
pub fn mentions(root: &Path, session: &str, texts: &[String]) -> Result<(bool, Vec<Vec<Mention>>)> {
    let path = root.join("journal.sqlite3");
    let db = if path.is_file() {
        let db = storage::read_database(&path)?;
        let table: Option<i64> = db
            .query_row(
                "SELECT 1 FROM sqlite_schema WHERE type='table' AND name='workspace_deliveries'",
                [],
                |row| row.get(0),
            )
            .optional()?;
        table.map(|_| db)
    } else {
        None
    };
    let found: Result<Vec<Vec<Mention>>> = texts
        .iter()
        .map(|text| {
            named(text)
                .into_iter()
                .map(|delivery| {
                    let recorded: Option<(Option<String>, String)> = match &db {
                        Some(db) => db
                            .query_row(
                                "SELECT json_extract(document,'$.provider_session'), phase \
                                 FROM workspace_deliveries WHERE id = ?1",
                                [&delivery],
                                |row| Ok((row.get(0)?, row.get(1)?)),
                            )
                            .optional()?,
                        None => None,
                    };
                    let (owner, phase) = recorded.clone().unwrap_or_default();
                    Ok(Mention {
                        standing: standing(
                            db.is_some(),
                            recorded.is_some(),
                            owner.as_deref() == Some(session),
                            &phase,
                        ),
                        delivery,
                    })
                })
                .collect()
        })
        .collect();
    Ok((db.is_some(), found?))
}

#[cfg(test)]
mod tests;
