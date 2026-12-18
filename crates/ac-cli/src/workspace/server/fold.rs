// A commander conversation fact: the last-seen message digest is recorded when the commander
// opens a conversation, and folding is derived from finished work, commander share and unseen posts.
use super::{Actor, ApiResult, App, Arc, Extension, Json, State, StatusCode, blocking, json};
use crate::{
    journal, storage,
    workspace::{drafts::generated, threads},
};
use rusqlite::OptionalExtension;
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Fold {
    thread: String,
    digest: String,
    revision: i64,
    // Older clients sent a manual Done flag. Folding is now derived from facts; the field is
    // accepted only so an in-flight old tab can still record itself as having seen these messages.
    #[serde(default, rename = "done")]
    _done: Option<bool>,
}

pub(super) async fn save(
    State(app): State<Arc<App>>,
    Extension(Actor(actor)): Extension<Actor>,
    Json(input): Json<Fold>,
) -> ApiResult {
    if actor != "commander" {
        return Err((
            StatusCode::FORBIDDEN,
            Json(json!({"error":"Only the commander can record a conversation as seen."})),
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
            rusqlite::params![input.thread, current.digest],
        )?;
        tx.commit()?;
        Ok(json!({"revision": revision + 1}))
    })
    .await
}
