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

/// The first line of the unanswered-message reminder, which names no delivery identity.
pub(super) const REMINDER: &str =
    "Unanswered messages on the workspace page. Reply on each conversation:";
/// Its earlier wording, still in archived conversations.
const EARLIER_REMINDER: &str =
    "Unanswered commander messages on the workspace page. Reply on each conversation:";

/// Whether a text is a reminder and nothing else. A person who adds words to a pasted one keeps
/// the message as theirs.
fn reminder(text: &str) -> bool {
    let mut lines = text
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .filter(|line| {
            !line.starts_with("<pasted_content") && !line.starts_with("</pasted_content")
        });
    let Some(first) = lines.next() else {
        return false;
    };
    [REMINDER, EARLIER_REMINDER].iter().any(|header| {
        first
            .strip_prefix(header)
            .is_some_and(|rest| rest.is_empty() || rest.trim_start().starts_with("- "))
    }) && lines.all(|line| line.starts_with("- "))
}

/// The identities a text names; providers wrap pasted text and overlord collapses whitespace,
/// so only the word sequence is matched.
pub fn named(text: &str) -> Vec<String> {
    let notice: Vec<&str> = NOTICE.split(' ').collect();
    if !notice.iter().all(|word| text.contains(word)) {
        return Vec::new();
    }
    let words: Vec<&str> = text.split_whitespace().collect();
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
        .enumerate()
        .map(|(at, text)| {
            // ac typed it, as its words show; the key is its own so that it counts for this row.
            let reminded = reminder(text).then(|| {
                Ok(Mention {
                    standing: standing(true, true, true),
                    delivery: format!("reminder-{at}"),
                })
            });
            named(text)
                .into_iter()
                .map(|delivery| {
                    let recorded: Option<Option<String>> = match &db {
                        Some(db) => db
                            .query_row(
                                "SELECT json_extract(document,'$.provider_session') \
                                 FROM workspace_deliveries WHERE id = ?1",
                                [&delivery],
                                |row| row.get(0),
                            )
                            .optional()?,
                        None => None,
                    };
                    Ok(Mention {
                        standing: standing(
                            db.is_some(),
                            recorded.is_some(),
                            recorded.flatten().as_deref() == Some(session),
                        ),
                        delivery,
                    })
                })
                .chain(reminded)
                .collect()
        })
        .collect();
    Ok((db.is_some(), found?))
}

#[cfg(test)]
mod tests;
