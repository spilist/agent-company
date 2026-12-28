use super::{Actor, ApiResult, App, Arc, Extension, Json, State, blocking, json};
use crate::{
    storage,
    workspace::{
        Result, connection,
        delivery::overlord::{self, Pane},
        store,
    },
};
use rusqlite::Connection;
use serde::Deserialize;
use std::path::Path;

#[derive(Deserialize)]
pub(super) struct Conversation {
    thread: String,
}

#[derive(Deserialize)]
pub(super) struct Choice {
    key: String,
    thread: String,
    pane: String,
    provider_session: String,
}

fn generation_main_holds(db: &Connection, thread: &str) -> Result<i64> {
    db.query_row(
        "SELECT generation FROM workspace_threads WHERE id=?1 AND route_role='main'
         AND json_extract(target,'$.kind')<>'task' AND id NOT GLOB 'terminal-*'",
        [thread],
        |row| row.get(0),
    )
    .map_err(|_| "Only a conversation that main holds can take a terminal.".into())
}

fn obstacle(db: &Connection, pane: &Pane, panes: &[Pane]) -> Result<Option<String>> {
    let agent = &pane.agent;
    let Some(provider) = pane.session_id.as_deref().filter(|_| !pane.state_approx) else {
        return Ok(Some(format!(
            "{agent} does not say for certain which session this window runs, so ac could type to the wrong one."
        )));
    };
    let running = panes
        .iter()
        .filter(|one| one.session_id.as_deref() == Some(provider));
    if running.count() > 1 {
        return Ok(Some("More than one window runs this session.".into()));
    }
    if !matches!(pane.delivery.as_deref(), Some("typed" | "prompt")) {
        return Ok(Some(format!("ac cannot type into {agent}.")));
    }
    if ac_agents::agent(agent).is_none() {
        return Ok(Some(format!("ac cannot read what {agent} answers.")));
    }
    connection::other_duty(db, provider, None)
}

fn local_panes(app: &App, actor: &str) -> Result<Vec<Pane>> {
    if actor != "commander" {
        return Err("Only the commander connects a terminal.".into());
    }
    let base = app
        .overlord()
        .ok_or("The terminal server is not configured.")?;
    let mut panes = overlord::sessions(base)
        .map_err(|error| format!("Terminals were not read: {}", overlord::problem(&*error)))?;
    panes.retain(|pane| !pane.agent.is_empty() && pane.agent != "shell");
    Ok(panes)
}

fn folder(pane: &Pane) -> &str {
    Path::new(&pane.cwd)
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("/")
}

pub(super) async fn choices(
    State(app): State<Arc<App>>,
    Extension(Actor(actor)): Extension<Actor>,
    super::Query(Conversation { thread }): super::Query<Conversation>,
) -> ApiResult {
    blocking(move || {
        let panes = local_panes(&app, &actor)?;
        let db = storage::read_database(&app.root.join("journal.sqlite3"))?;
        generation_main_holds(&db, &thread)?;
        let rows = panes
            .iter()
            .map(|pane| {
                let said = pane.latest_request.as_deref().unwrap_or_default();
                Ok(
                    json!({"pane":pane.pane,"agent":pane.agent,"folder":folder(pane),
                    "said":said.chars().take(120).collect::<String>(),
                    "provider_session":pane.session_id,"obstacle":obstacle(&db, pane, &panes)?}),
                )
            })
            .collect::<Result<Vec<_>>>()?;
        Ok(json!({ "panes": rows }))
    })
    .await
}

pub(super) async fn connect(
    State(app): State<Arc<App>>,
    Extension(Actor(actor)): Extension<Actor>,
    Json(choice): Json<Choice>,
) -> ApiResult {
    blocking(move || {
        let panes = local_panes(&app, &actor)?;
        let provider = choice.provider_session;
        let pane = panes
            .iter()
            .find(|one| one.pane == choice.pane && one.session_id.as_ref() == Some(&provider))
            .ok_or("That window no longer runs the session you chose.")?;
        let db = storage::read_database(&app.root.join("journal.sqlite3"))?;
        let generation = generation_main_holds(&db, &choice.thread)?;
        if let Some(obstacle) = obstacle(&db, pane, &panes)? {
            return Err(obstacle.into());
        }
        let apply = |step: &str, command, origin| {
            let key = format!("{step}-{}", choice.key);
            let request = json!({"key":key,"actor":actor,"command":command});
            let request = serde_json::from_value(request)?;
            store::apply_from(&app.root, &request, "authenticated_workspace", origin)
        };
        let known: Option<String> = db.query_row(
            "SELECT max(id) FROM workspace_sessions
             WHERE json_extract(document,'$.provider_session')=?1",
            [&provider],
            |row| row.get(0),
        )?;
        let digest = storage::digest(provider.as_bytes());
        let session = known.clone().unwrap_or(format!("{}-{}", pane.agent, &digest[..16]));
        if known.is_none() {
            let label = format!("{} in {}", pane.agent, folder(pane));
            let command = json!({"operation":"register","session":session,"engine":pane.agent,
                "provider_session":provider,"label":label});
            apply("register", command, None)?;
        }
        let command = json!({"operation":"assign","thread":choice.thread,"generation":generation,
            "expected":null,"session":session,"reason":"The commander connected this terminal session."});
        apply("connect", command, Some(connection::ORIGIN))
    })
    .await
}
