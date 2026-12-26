use super::{Observation, Selection, SnapshotKind, project, tag};
use crate::storage;
use crate::workspace::{Result, delivery, store::schema, types::*};
use rusqlite::Connection;
use serde_json::Value;
use std::{collections::HashSet, path::Path};

pub(super) fn named<'a>(
    session: Option<&'a str>,
    visible: &'a [Thread],
    comments: &'a [Comment],
    interpretations: &'a [Value],
) -> HashSet<&'a str> {
    (visible.iter().filter_map(|t| t.session.as_deref()))
        .chain(comments.iter().map(|c| c.actor.as_str()))
        .chain(interpretations.iter().filter_map(|i| i["actor"].as_str()))
        .chain(session)
        .collect()
}

type Deliver = Box<dyn FnOnce(&Connection) -> Result<delivery::Projection>>;

pub(super) fn deliver(
    beside: Option<Connection>,
    every: Vec<Thread>,
    only: Option<(HashSet<String>, bool)>,
    owners: HashSet<String>,
    detail: bool,
) -> Deliver {
    let project = move |db: &Connection| {
        let only = only.as_ref().map(|(threads, history)| delivery::Only {
            threads,
            owners: &owners,
            history: *history,
        });
        delivery::project(db, None, &every, only, detail).map_err(|e| e.to_string())
    };
    let Some(db) = beside else {
        return Box::new(move |db| Ok(project(db)?));
    };
    let reading = std::thread::spawn(move || project(&db));
    Box::new(move |_| {
        Ok(reading
            .join()
            .map_err(|_| "The delivery reading failed")??)
    })
}

pub(in crate::workspace) fn conditional_snapshot(
    root: &Path,
    selection: Selection<'_>,
    view: &str,
    revision: Option<i64>,
    matches: impl FnOnce(&str) -> bool,
) -> Result<(String, Option<View>)> {
    if selection.kind != SnapshotKind::Look {
        super::super::sync_terminal(root);
    }
    let path = root.join("journal.sqlite3");
    let paged = selection.kind == SnapshotKind::First || selection.screen.is_some();
    let (db, beside) = match paged && selection.session.is_none() {
        true => storage::read_pair(&path)?,
        false => {
            let db = storage::read_database(&path)?;
            db.execute_batch("BEGIN")?;
            (db, None)
        }
    };
    schema(&db)?;
    let observed = Observation::read(&db, root)?;
    let tag = format!(
        "\"{}\"",
        tag(&db, root, view, revision, &observed, &selection)?
    );
    if matches(&tag) {
        return Ok((tag, None));
    }
    let made = project(&db, root, (selection, beside), observed, &mut |_| {})?;
    Ok((tag, Some(made)))
}
