use super::{Actor, ApiResult, App, Arc, Extension, Json, State, blocking};
use crate::{journal, storage, workspace};
use serde::Deserialize;

pub(super) async fn register(
    State(app): State<Arc<App>>,
    Extension(actor): Extension<Actor>,
    Json(observation): Json<workspace::tool_receipts::Observation>,
) -> ApiResult {
    blocking(move || {
        let mut db = storage::database(&app.root.join("journal.sqlite3"))?;
        let tx = journal::store::begin(&mut db)?;
        let result = workspace::tool_receipts::register(&tx, &actor.0, &observation)?;
        tx.commit()?;
        Ok(result)
    })
    .await
}

#[derive(Deserialize)]
pub(super) struct Close {
    session: String,
    tool: String,
}

pub(super) async fn close(
    State(app): State<Arc<App>>,
    Extension(actor): Extension<Actor>,
    Json(observation): Json<Close>,
) -> ApiResult {
    blocking(move || {
        let mut db = storage::database(&app.root.join("journal.sqlite3"))?;
        let tx = journal::store::begin(&mut db)?;
        workspace::tool_receipts::close(&tx, &actor.0, &observation.session, &observation.tool)?;
        tx.commit()?;
        Ok(serde_json::json!({"closed":true}))
    })
    .await
}

#[derive(Deserialize)]
pub(super) struct Retire {
    session: String,
    #[serde(default)]
    abandon_unconfirmed: bool,
}

pub(super) async fn retire(
    State(app): State<Arc<App>>,
    Extension(actor): Extension<Actor>,
    Json(request): Json<Retire>,
) -> ApiResult {
    blocking(move || {
        let mut db = storage::database(&app.root.join("journal.sqlite3"))?;
        let tx = journal::store::begin(&mut db)?;
        let result = workspace::tool_receipts::retire(
            &tx,
            &actor.0,
            &request.session,
            request.abandon_unconfirmed,
        )?;
        tx.commit()?;
        Ok(result)
    })
    .await
}
