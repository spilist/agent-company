use super::{Observation, Selection, SnapshotKind};
use crate::storage;
use crate::workspace::{Result, promises, schedule, store::history, worker};
use rusqlite::Connection;
use std::{fs, path::Path};

pub(super) fn tag(
    tx: &Connection,
    root: &Path,
    view: &str,
    revision: Option<i64>,
    observed: &Observation,
    selection: &Selection<'_>,
) -> Result<String> {
    let conditions = serde_json::to_string(&observed.conditions)?;
    let count = serde_json::to_string(&observed.occurrences)?;
    let overdue = promises::overdue_tag(tx)?;
    let late = schedule::goal_check::reading_tag(tx)?;
    let perf = serde_json::to_string(&observed.performance)?;
    let machines = worker::machines::tag(root);
    let whole = selection.screen.as_ref().is_none_or(|s| s.scope.is_none());
    let archive =
        (selection.kind == SnapshotKind::Full && whole).then(|| history::terminal::stamps(root));
    let devices = &observed.devices;
    let catalogs = observed.repositories.catalog_stamp();
    let files: Vec<_> = tx
        .prepare("SELECT json_extract(document,'$.path') FROM workspace_publications")?
        .query_map([], |row| row.get::<_, String>(0))?
        .map(|path| {
            Ok(fs::symlink_metadata(root.join(path?))
                .map(|file| (file.len(), file.modified().ok()))
                .ok())
        })
        .collect::<Result<_>>()?;
    // Schedules and their samples change only with this journal revision.
    let revision = revision.map_or_else(
        || format!("{:?}", std::time::SystemTime::now()),
        |revision| revision.to_string(),
    );
    Ok(storage::digest(
        format!("{view}{revision}{conditions}{count}{overdue}{late}{perf}{machines}{archive:?}{devices:?}{catalogs:?}{files:?}")
            .as_bytes(),
    ))
}
