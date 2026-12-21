use super::{Result, Value, overlord, own_facts};
use crate::workspace::server::{Actor, ApiResult, App, blocking};
use axum::extract::{Extension, Query, State};
use rusqlite::{Connection, OptionalExtension};
use std::path::Path;
use std::sync::Arc;

pub(super) fn fenced(db: &Connection, root: &Path, session: &str) -> Result<bool> {
    let Some(host) = super::super::host::starter(root, session) else {
        return Ok(false);
    };
    let id: Option<String> = db.query_row(
        "SELECT id FROM workspace_grants WHERE id=?1 AND revoked_at IS NOT NULL AND revocation_reason=?2",
        [&format!("{session}-grant"), &format!("{host} went silent")],
        |row| row.get(0),
    ).optional()?;
    Ok(id.is_some())
}

pub(super) fn matching(pane: &overlord::Pane, seen: &Value, record: &Value, fenced: bool) -> bool {
    !fenced
        || if pane.agent == "shell" {
            serde_json::json!(pane.pid) == record["pid"]
                && serde_json::json!(pane.started) == record["started"]
        } else {
            !pane.state_approx
                && pane.session_id.is_some()
                && pane.session_id.as_deref() == seen["provider_session"].as_str()
        }
}

#[derive(serde::Deserialize)]
pub(in crate::workspace) struct Observed {
    task: String,
    retirement: Option<bool>,
    release: Option<bool>,
}

/// GET handler for `/worker-facts`: [`own_facts`] of the presented key's session, never another's.
pub(in crate::workspace) async fn serve_facts(
    State(app): State<Arc<App>>,
    Extension(Actor(actor)): Extension<Actor>,
    Query(Observed {
        task,
        retirement,
        release,
    }): Query<Observed>,
) -> ApiResult {
    blocking(move || {
        crate::journal::store::validate_key(&task)?;
        let facts = own_facts(&app.root, &actor, &task, release == Some(true))?;
        // Older peers might type exit into an idle cancelled worker, or
        // release its slot on a missed listing. They still run discovery.
        if facts["retiring"] == true && retirement != Some(true) {
            let problem = "Update the peer before cleaning up this cancelled worker";
            if let Some(host) = super::super::host::starter(&app.root, &actor) {
                super::super::host::note(&app.root, &host, "refusal", Some(problem), None);
            }
            return Err(problem.into());
        }
        Ok(facts)
    })
    .await
}
