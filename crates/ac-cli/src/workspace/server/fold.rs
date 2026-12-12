// A commander display preference, separate from journal and delivery state.
use super::{Actor, ApiResult, App, Arc, Extension, Json, State, StatusCode, blocking, json};
use crate::{
    journal, storage,
    workspace::{Result, drafts::generated, threads},
};
use rusqlite::OptionalExtension;
use serde::Deserialize;
use serde_json::Value;
use std::path::Path;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Fold {
    thread: String,
    digest: String,
    revision: i64,
    done: bool,
}

pub(super) async fn save(
    State(app): State<Arc<App>>,
    Extension(Actor(actor)): Extension<Actor>,
    Json(input): Json<Fold>,
) -> ApiResult {
    if actor != "commander" {
        return Err((
            StatusCode::FORBIDDEN,
            Json(json!({"error":"Only the commander can mark a conversation done."})),
        ));
    }
    blocking(move || {
        let mut db = storage::database(&app.root.join("journal.sqlite3"))?;
        let tx = journal::store::begin(&mut db)?;
        threads::target(&tx, &input.thread)?;
        let current = threads::coverage(&tx, &input.thread)?;
        let revision: i64 = tx
            .query_row(
                "SELECT revision FROM workspace_conversation_folds WHERE thread=?1",
                [&input.thread],
                |row| row.get(0),
            )
            .optional()?
            .unwrap_or_default();
        if !generated::may_fold(
            actor == "commander",
            current.digest == input.digest,
            revision == input.revision,
        ) {
            return Err("This conversation changed. Review it before trying again.".into());
        }
        tx.execute(
            "INSERT INTO workspace_conversation_folds(thread,digest,revision) VALUES (?1,?2,1)
             ON CONFLICT(thread) DO UPDATE SET digest=excluded.digest,revision=revision+1",
            rusqlite::params![input.thread, input.done.then_some(current.digest)],
        )?;
        tx.commit()?;
        Ok(json!({"revision": revision + 1}))
    })
    .await
}

// Compare with the messages in this snapshot, even if a newer post arrived during the read.
pub(super) fn annotate(root: &Path, viewer: &str, view: &mut Value) -> Result<()> {
    if viewer != "commander" {
        return Ok(());
    }
    let db = storage::read_database(&root.join("journal.sqlite3"))?;
    let saved = db
        .prepare("SELECT thread,digest,revision FROM workspace_conversation_folds")?
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                (row.get::<_, Option<String>>(1)?, row.get::<_, i64>(2)?),
            ))
        })?
        .collect::<rusqlite::Result<std::collections::HashMap<_, _>>>()?;
    for thread in view["threads"]
        .as_array_mut()
        .ok_or("Missing conversations")?
    {
        if let Some((digest, revision)) = saved.get(thread["id"].as_str().ok_or("Missing thread")?)
        {
            thread["fold_revision"] = json!(revision);
            thread["done"] = json!(generated::folded(
                digest.is_some(),
                digest.as_deref() == thread["coverage"]["digest"].as_str()
            ));
        }
    }
    Ok(())
}
