use super::super::{Result, host, retire, rules};
use crate::workspace::{
    server::{Actor, ApiResult, App, blocking},
    worker::{outcome, reclaim},
};
use axum::extract::{Extension, Query, State};
use rusqlite::OptionalExtension;
use serde_json::{Value, json};
use std::{path::Path, sync::Arc};

/// What `follow` reads about its own worker, served as `/worker-facts?task=TASK` for the session
/// of the presented key only. The same rows `/state` shows, without the rest of the workspace, so
/// the answer includes only the current take and bounded observation evidence.
/// A revoked grant still counts, and an absent task gives false facts, as in `/state`.
fn own_facts(root: &Path, session: &str, task: &str, release: bool) -> Result<Value> {
    let mut db = crate::storage::read_database(&root.join("journal.sqlite3"))?;
    let tx = db.transaction()?;
    let version: u32 = tx.pragma_query_value(None, "user_version", |row| row.get(0))?;
    if version != crate::journal::store::SCHEMA_VERSION {
        return Err("Workspace journal schema does not match this server".into());
    }
    let text = |sql: &str, parameters: &[&str]| -> Result<Option<String>> {
        let parameters = rusqlite::params_from_iter(parameters);
        Ok(tx
            .query_row(sql, parameters, |row| row.get(0))
            .optional()?
            .flatten())
    };
    let target = format!("task:{task}");
    let authority = retire::revoked(&tx, session, task)?;
    let cancelled = retire::cancelled(&tx, root, session, task)?;
    let route = text(
        "SELECT id FROM workspace_threads WHERE session=?1 AND target_key=?2 ORDER BY id=?3 DESC LIMIT 1",
        &[session, &target, task],
    )?;
    let task = retire::task_document(&tx, task)?;
    let registered = text(
        "SELECT document FROM workspace_sessions WHERE id = ?1",
        &[session],
    )?
    .map(|document| serde_json::from_str::<super::super::Session>(&document))
    .transpose()?;
    let mut facts = json!({
        "grant": text("SELECT id FROM workspace_grants WHERE id = ?1", &[&format!("{session}-grant")])?.is_some(),
        "taken": task.as_ref().is_some_and(|t| t.sorties.iter().any(|s| s.owner == session)),
        "reported": retire::reported(task.as_ref(), session),
        "assigned": route.is_some(),
        "routed": authority == Some(false) && task.as_ref().is_some_and(|t| route.as_deref() == Some(t.id.as_str())),
        "phase": task.as_ref().map(|t| &t.state.phase),
        "provider_session": registered.as_ref().map(|s| &s.provider_session),
    });
    if rules::peer_silent(cancelled, authority == Some(true))
        || (facts["reported"] == true && retire::active(&tx, session)?)
    {
        facts["retiring"] = json!(true);
    }
    if let (Some(reg), Some(task)) = (registered, task)
        && let Some(take) = task.sorties.iter().find(|s| {
            Some(&s.id) == task.current_sortie.as_ref()
                && s.owner == session
                && task.state.phase == crate::journal::generated::Phase::Running
        })
    {
        facts["sortie"] = json!(take);
        facts["engine"] = json!(reg.engine);
        facts["idle"] = json!(outcome::Episode::last(&tx, &task.id, &take.id)?);
        if reg.engine == "opencode" {
            let mut notices = tx.prepare("SELECT id FROM workspace_comments WHERE thread=?1 AND actor=?2 AND id LIKE 'worker-limit-%' ORDER BY sequence DESC LIMIT 2")?;
            facts["comments"] = json!(
                notices
                    .query_map([&task.id, session], |r| Ok(
                        json!({"id":r.get::<_,String>(0)?})
                    ))?
                    .collect::<rusqlite::Result<Vec<_>>>()?
            );
        }
    }
    if release {
        facts["limit_sequence"] = json!(reclaim::limit_sequence(&tx, session)?);
    }
    Ok(facts)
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
            if let Some(host) = host::starter(&app.root, &actor) {
                host::note(&app.root, &host, "refusal", Some(problem), None);
            }
            return Err(problem.into());
        }
        Ok(facts)
    })
    .await
}
