//! The reply and source history of the workspace snapshot.
use crate::workspace::{
    self, Result,
    types::{Comment, History, Thread},
};
use rusqlite::Connection;
use serde_json::Value;
use std::collections::HashMap;

pub(super) fn read(
    tx: &Connection,
    session: Option<&str>,
    every: &[Thread],
    threads: &[Thread],
    interpretations: &[Value],
    comments: &mut [Comment],
) -> Result<History> {
    acknowledgements(tx, comments)?;
    let mut owed_replies = workspace::owed::project(tx, every)?;
    owed_replies.retain(|reply| session.is_none_or(|s| s == reply.session));
    let promises = workspace::promises::project(tx, threads)?;
    let message_outcomes = workspace::promises::outcomes(tx, threads)?;
    let message_partitions = workspace::partition::project(tx, threads)?;
    Ok(History {
        work_sources: workspace::work_sources::project(tx, interpretations)?,
        owed_replies,
        promises,
        message_outcomes,
        message_partitions,
    })
}

// The primary key is (session, comment). Walk it once in session order
// instead of scanning every acknowledgement for each visible comment.
fn acknowledgements(db: &Connection, comments: &mut [Comment]) -> Result<()> {
    if comments.is_empty() {
        return Ok(());
    }
    let mut visible: HashMap<_, _> = comments
        .iter_mut()
        .map(|comment| {
            let latest = comment.amended.as_ref().map_or(0, |a| a.sequence);
            (comment.id.as_str(), (latest, &mut comment.acknowledged_by))
        })
        .collect();
    let mut statement = db.prepare(
        "SELECT comment,session,amendment FROM workspace_acknowledgements ORDER BY session",
    )?;
    let mut rows = statement.query([])?;
    while let Some(row) = rows.next()? {
        if let Some((latest, readers)) = visible.get_mut(row.get_ref(0)?.as_str()?) {
            let held = u64::try_from(row.get::<_, i64>(2)?).ok();
            if !workspace::delivery::generated::outstanding(held, *latest) {
                readers.push(row.get(1)?);
            }
        }
    }
    Ok(())
}
