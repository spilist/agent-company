use super::{Observation, Selection, SnapshotKind, project, tag};
use crate::storage;
use crate::workspace::{Result, delivery, store::schema, threads, types::*};
use rusqlite::Connection;
use std::{collections::HashSet, path::Path};

pub(in crate::workspace) struct TaskReads {
    db: Connection,
    revision: Option<i64>,
    common: Common,
}

pub(super) enum Reads<'a> {
    Alone,
    Beside(Option<Connection>),
    Common(&'a Common),
}

impl<'a> Reads<'a> {
    pub fn split(self) -> (Option<&'a Common>, Option<Connection>) {
        match self {
            Reads::Alone => (None, None),
            Reads::Beside(db) => (None, db),
            Reads::Common(common) => (Some(common), None),
        }
    }
}

type Deliver = Box<dyn FnOnce(&Connection) -> Result<delivery::Projection>>;

pub(super) fn deliver(
    beside: Option<Connection>,
    every: Vec<Thread>,
    only: Option<HashSet<String>>,
    owners: HashSet<String>,
    detail: bool,
) -> Deliver {
    let project = move |db: &Connection| {
        let only = only.as_ref().map(|threads| delivery::Only {
            threads,
            owners: &owners,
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

pub(in crate::workspace) struct Common {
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
        let common = Reads::Common(&self.common);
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
    let beside = Reads::Beside(beside);
    tagged(&db, root, selection, view, revision, beside, matches)
}

fn tagged(
    tx: &Connection,
    root: &Path,
    selection: Selection<'_>,
    view: &str,
    revision: Option<i64>,
    reads: Reads<'_>,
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
        let selected = (selection, reads);
        Some(project(tx, root, selected, observed, &mut |_| {})?)
    };
    Ok((tag, body))
}
