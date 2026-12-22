use super::{Observation, Selection, project, read, tag};
use crate::storage;
use crate::workspace::{Result, delivery, store::schema, threads, types::*};
use rusqlite::Connection;
use std::path::Path;

pub(in crate::workspace) struct TaskReads {
    db: Connection,
    revision: Option<i64>,
    common: Common,
}

pub(super) struct Common {
    pub every: Vec<Thread>,
    pub delivery: delivery::Projection,
}

impl TaskReads {
    pub fn open(root: &Path, revision: Option<i64>) -> Result<Self> {
        let db = storage::read_database(&root.join("journal.sqlite3"))?;
        db.execute_batch("BEGIN")?;
        schema(&db)?;
        let every = threads::all(&db)?;
        let delivery = delivery::project(&db, None, &every, None, false)?;
        let common = Common { every, delivery };
        Ok(Self {
            db,
            revision,
            common,
        })
    }

    pub fn read(
        &self,
        root: &Path,
        selection: Selection<'_>,
        view: &str,
    ) -> Result<(String, Option<View>)> {
        if selection.task.is_none() || selection.session.is_none() || selection.detail {
            return Err("Only a session's task read shares this transaction".into());
        }
        let common = Some(&self.common);
        tagged(
            &self.db,
            root,
            selection,
            view,
            self.revision,
            common,
            |_| false,
        )
    }
}

pub(in crate::workspace) fn conditional_snapshot(
    root: &Path,
    selection: Selection<'_>,
    view: &str,
    revision: Option<i64>,
    matches: impl FnOnce(&str) -> bool,
) -> Result<(String, Option<View>)> {
    read(root, |tx| {
        tagged(tx, root, selection, view, revision, None, matches)
    })
}

fn tagged(
    tx: &Connection,
    root: &Path,
    selection: Selection<'_>,
    view: &str,
    revision: Option<i64>,
    common: Option<&Common>,
    matches: impl FnOnce(&str) -> bool,
) -> Result<(String, Option<View>)> {
    let observed = Observation::read(tx, root)?;
    let tag = format!(
        "\"{}\"",
        tag(tx, root, view, revision, &observed, &selection)?
    );
    let body = if matches(&tag) {
        None
    } else {
        let selected = (selection, common);
        Some(project(tx, root, selected, observed, &mut |_| {})?)
    };
    Ok((tag, body))
}
