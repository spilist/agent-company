use super::standing;
use crate::{
    storage,
    workspace::{Result, duty, perf, promises, push},
};
use std::{fs, path::Path};

pub fn tag(root: &Path, view: &str, revision: Option<i64>) -> Result<String> {
    let mut db = storage::read_database(&root.join("journal.sqlite3"))?;
    let tx = db.transaction()?;
    let conditions = serde_json::to_string(&standing(&tx, root)?)?;
    let count = serde_json::to_string(&duty::count(&tx)?)?;
    let overdue = promises::overdue_tag(&tx)?;
    let perf = serde_json::to_string(&perf::projection(root))?;
    let machines = crate::workspace::worker::machines::tag(root);
    let devices = push::devices::counts_readonly(root);
    let checkouts = crate::workspace::repositories::checkouts();
    let catalogs: Vec<_> = crate::workspace::repositories::all(&tx)?
        .into_iter()
        .filter_map(|repo| checkouts.get(&repo.slug))
        .map(|path| {
            let info = fs::metadata(path.join("docs/Areas.yaml"))
                .map(|m| (m.len(), m.modified().ok()))
                .ok();
            (path, info)
        })
        .collect();
    let files: Vec<_> = tx
        .prepare("SELECT json_extract(document,'$.path') FROM workspace_publications")?
        .query_map([], |row| row.get::<_, String>(0))?
        .map(|path| {
            Ok(fs::symlink_metadata(root.join(path?))
                .map(|file| (file.len(), file.modified().ok()))
                .ok())
        })
        .collect::<Result<_>>()?;
    let revision = revision.map_or_else(
        || format!("{:?}", std::time::SystemTime::now()),
        |revision| revision.to_string(),
    );
    Ok(storage::digest(
        format!("{view}{revision}{conditions}{count}{overdue}{perf}{machines}{devices:?}{catalogs:?}{files:?}")
            .as_bytes(),
    ))
}
