use super::*;
use crate::{
    journal, storage,
    workspace::{client, credentials, lifecycle, threads, types::Target},
};
use rusqlite::OptionalExtension;
use serde_json::json;

pub(super) fn valid_origin(root: &Path, origin: &str) -> Result<bool> {
    let db = storage::read_database(&root.join("journal.sqlite3"))?;
    let target: Option<String> = db
        .query_row(
            "SELECT target FROM workspace_threads WHERE id=?1 AND id IN (SELECT id FROM tasks)",
            [origin],
            |row| row.get(0),
        )
        .optional()?;
    Ok(match target {
        Some(target) => {
            serde_json::from_str::<Target>(&target)? == Target::Task { id: origin.into() }
        }
        None => false,
    })
}

fn open(root: &Path, endpoint: &str, row: &Row, before: Option<&Row>) -> Result<()> {
    let Some(origin) = row.origin.as_deref() else {
        return Ok(());
    };
    let db = storage::read_database(&root.join("journal.sqlite3"))?;
    let key = format!("state-build-{}", row.rev);
    if db
        .prepare("SELECT 1 FROM workspace_requests WHERE key=?1")?
        .exists([&key])?
    {
        return Ok(());
    }
    // The install records an origin it could not read.
    if !valid_origin(root, origin)? {
        return Ok(());
    }
    let main = lifecycle::main_session(&db)?.ok_or("No bound main for installation evidence")?;
    let credential = credentials::path(root, Some(&main))?;
    let parent: journal::types::Task =
        journal::store::load(&db, "SELECT document FROM tasks WHERE id=?1", origin)?;
    let basis = threads::basis(&db, origin)?;
    let revision = basis
        .task
        .as_ref()
        .ok_or("Performance origin must be a task")?
        .expected
        .mission_revision;
    let against = before.map_or_else(String::new, |before| {
        format!(
            " against {} at {} ({:.3} ms), {:.2}x",
            before.rev,
            before.at,
            before.ms,
            row.ms / before.ms
        )
    });
    let pairs = row
        .confirmation()
        .map_or_else(String::new, |confirmation| confirmation.summary());
    client::session_call(
        endpoint,
        &credential,
        "commands",
        Some(&json!({"key":key,"command":{
            "operation":"work","thread":origin,"basis":basis,"mission":parent.mission,
            "mission_revision":revision,"session":null,"consumer":main,"repository":parent.repository,
            "title":"Investigate installed state-build regression",
            "requirements":format!("1. Counterexample: the installed state-build stays clearly slower than the release before it.\nVerify the cause and recovery on the installed store before acceptance. Installed state-build {} at {} measured {:.3} ms{against}; {pairs}. Sample {} in evidence/perf-series.jsonl holds the time of each phase.", row.rev, row.at, row.ms, row.id)
        }})),
    )?;
    Ok(())
}

pub(crate) fn tick(
    root: &Path,
    endpoint: &str,
    idle: &mut Option<(u64, SystemTime)>,
) -> Result<()> {
    use std::os::unix::fs::MetadataExt;
    let file = series_file(root);
    let meta = match fs::metadata(&file) {
        Ok(meta) => meta,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e.into()),
    };
    let version = (meta.ino(), meta.modified()?);
    if *idle == Some(version) {
        return Ok(());
    }
    let rows = read_rows(&file)?;
    let (mut before, mut opened) = (None, Ok(()));
    for row in &rows {
        if let Err(error) = open(root, endpoint, row, before) {
            opened = Err(error);
        }
        before = Some(row);
    }
    opened?;
    *idle = Some(version);
    Ok(())
}
