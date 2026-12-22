use super::{Actor, ApiResult, App, Arc, Extension, Json, State, StatusCode, blocking, json};
use crate::{journal, storage, workspace::Result};
use rusqlite::{Connection, OptionalExtension, params};
use serde::Deserialize;
use serde_json::Value;
use std::{net::IpAddr, path::Path, time::Duration};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Open {
    key: String,
    thread: String,
}

pub(super) async fn open(
    State(app): State<Arc<App>>,
    Extension(Actor(actor)): Extension<Actor>,
    Json(input): Json<Open>,
) -> ApiResult {
    if actor != "commander" {
        return Err((
            StatusCode::FORBIDDEN,
            Json(json!({"error":"Only the commander can open a terminal."})),
        ));
    }
    blocking(move || create(&app, &input)).await
}

fn local(base: &str) -> bool {
    base.parse::<axum::http::Uri>().ok().is_some_and(|uri| {
        uri.scheme_str() == Some("http")
            && uri
                .host()
                .and_then(|h| h.parse::<IpAddr>().ok())
                .is_some_and(|ip| ip.is_loopback())
            && uri.path() == "/"
            && uri.query().is_none()
    })
}

fn record(db: &Connection, key: &str) -> Result<Option<Value>> {
    Ok(db.query_row("SELECT key,thread,actor,recorded_at,status,host,pane FROM workspace_terminal_openings WHERE key=?1", [key], |r| Ok(json!({"key":r.get::<_,String>(0)?,"thread":r.get::<_,String>(1)?,"actor":r.get::<_,String>(2)?,"recorded_at":r.get::<_,String>(3)?,"status":r.get::<_,String>(4)?,"host":r.get::<_,Option<String>>(5)?,"pane":r.get::<_,Option<String>>(6)?}))).optional()?)
}

pub(super) fn all(root: &Path, threads: &[super::super::board::ThreadView]) -> Result<Value> {
    let ids: Vec<String> = threads.iter().map(|t| t.thread.id.clone()).collect();
    all_for(root, &ids)
}

pub(super) fn all_for(root: &Path, threads: &[String]) -> Result<Value> {
    let db = storage::read_database(&root.join("journal.sqlite3"))?;
    let keys = db
        .prepare("SELECT key FROM workspace_terminal_openings ORDER BY recorded_at,key")?
        .query_map([], |r| r.get::<_, String>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let records = keys
        .iter()
        .map(|key| record(&db, key))
        .collect::<Result<Vec<_>>>()?;
    Ok(json!(
        records
            .into_iter()
            .flatten()
            .filter(|r| threads.iter().any(|id| &r["thread"] == id))
            .collect::<Vec<_>>()
    ))
}

fn repository(db: &Connection, thread: &str) -> Result<(String, bool)> {
    let target: Option<String> = db
        .query_row(
            "SELECT target FROM workspace_threads WHERE id=?1",
            [thread],
            |r| r.get(0),
        )
        .optional()?;
    let target: Value = serde_json::from_str(&target.ok_or("No such conversation")?)?;
    let mut tasks = Vec::new();
    if target["kind"] == "task"
        && let Some(id) = target["id"].as_str()
    {
        tasks.push(id.to_owned());
    }
    let linked = db.prepare("SELECT json_extract(document,'$.object') FROM workspace_interpretations WHERE thread=?1 AND json_extract(document,'$.kind')='work'")?.query_map([thread], |r| r.get::<_,String>(0))?.collect::<rusqlite::Result<Vec<_>>>()?;
    tasks.extend(linked);
    tasks.sort();
    tasks.dedup();
    let unambiguous = tasks.len() == 1;
    if !super::super::repositories::generated::terminal_access(true, true, true, true, unambiguous)
    {
        return Err(
            "This conversation needs exactly one linked task to choose a repository.".into(),
        );
    }
    let (task, mission): (String, String) = db.query_row(
        "SELECT t.document,m.document FROM tasks t JOIN missions m ON m.id=t.mission WHERE t.id=?1",
        [&tasks[0]],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    let task: Value = serde_json::from_str(&task)?;
    let mission: Value = serde_json::from_str(&mission)?;
    let named = |value: &Value| value["repository"].as_str().map(str::to_owned);
    Ok((
        super::super::repositories::generated::repository_of(&named(&task), &named(&mission)),
        unambiguous,
    ))
}

fn create(app: &App, input: &Open) -> Result<Value> {
    journal::store::validate_key(&input.key)?;
    let mut db = storage::database(&app.root.join("journal.sqlite3"))?;
    let tx = journal::store::begin(&mut db)?;
    if let Some(existing) = record(&tx, &input.key)? {
        if existing["thread"] != input.thread || existing["actor"] != "commander" {
            return Err("Request key already identifies a different opening.".into());
        }
        return Ok(existing);
    }
    let (base, _) = app.overlord.as_ref().ok_or("Overlord is not configured")?;
    let local_daemon = local(base);
    let (slug, unambiguous) = repository(&tx, &input.thread)?;
    let registered = super::super::repositories::exists(&tx, &slug)?;
    let checkout = super::super::repositories::checkouts()
        .remove(&slug)
        .filter(|p| p.is_absolute())
        .and_then(|p| p.canonicalize().ok())
        .filter(|p| p.is_dir());
    if !super::super::repositories::generated::terminal_access(
        true,
        registered,
        checkout.is_some(),
        local_daemon,
        unambiguous,
    ) {
        return Err(if !local_daemon {
            "Terminal opening requires an Overlord on this machine's loopback address."
        } else if !registered {
            "The task repository is not registered."
        } else {
            "This machine has no checkout for the task repository."
        }
        .into());
    }
    let cwd = checkout.ok_or("This machine has no checkout for the task repository.")?;
    let cwd = cwd.to_str().ok_or("Checkout path is not UTF-8")?;
    let host = super::super::delivery::host(base)?;
    if host.is_empty() {
        return Err("Overlord named no host.".into());
    }
    let count: i64 = tx.query_row(
        "SELECT COUNT(*) FROM workspace_terminal_openings",
        [],
        |r| r.get(0),
    )?;
    if count >= 10000 {
        return Err("Terminal opening history is full; no window was created.".into());
    }
    tx.execute("INSERT INTO workspace_terminal_openings(key,thread,actor,recorded_at,status) VALUES (?1,?2,'commander',strftime('%Y-%m-%dT%H:%M:%fZ','now'),'uncertain')",params![input.key,input.thread])?;
    tx.commit().map_err(|e| {
        super::store::ReceiptUncertain(format!(
            "Opening reservation may have been recorded ({e}); check Overlord."
        ))
    })?;
    let request_id = format!("act-{}", storage::digest(input.key.as_bytes()));
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .max_redirects(0)
        .http_status_as_error(false)
        .timeout_global(Some(Duration::from_secs(10)))
        .build()
        .into();
    let answer = agent
        .post(format!("{base}/api/terminal-create"))
        .header("x-overlord", "ac")
        .send_json(json!({"request_id":request_id,"kind":"window","target":null,"cwd":cwd}));
    if let Ok(mut response) = answer
        && response.status().is_success()
        && let Ok(body) = response.body_mut().read_json::<Value>()
        && let Some(pane) = body["pane"].as_str()
        && crate::workspace::delivery::overlord::pane_id(pane)
    {
        db.execute(
            "UPDATE workspace_terminal_openings SET status='opened',host=?2,pane=?3 WHERE key=?1",
            params![input.key, host, pane],
        )
        .map_err(|e| {
            super::store::ReceiptUncertain(format!(
                "Window may have opened but its result could not be saved ({e}); check Overlord."
            ))
        })?;
    }
    record(&db, &input.key)
        .map_err(|e| {
            super::store::ReceiptUncertain(format!(
                "Window result could not be read ({e}); check Overlord."
            ))
        })?
        .ok_or_else(|| {
            super::store::ReceiptUncertain("Opening record disappeared; check Overlord.".into())
                .into()
        })
}

#[cfg(test)]
mod tests {
    use super::repository;
    use rusqlite::Connection;

    #[test]
    fn repository_requires_one_distinct_linked_task() {
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch(
            r#"
            CREATE TABLE workspace_threads(id TEXT, target TEXT);
            CREATE TABLE workspace_interpretations(thread TEXT, document TEXT);
            CREATE TABLE missions(id TEXT, document TEXT);
            CREATE TABLE tasks(id TEXT, mission TEXT, document TEXT);
            INSERT INTO workspace_threads VALUES('postit', '{"kind":"main"}');
            INSERT INTO missions VALUES('goal', '{"repository":"goal-repo"}');
            INSERT INTO tasks VALUES('one', 'goal', '{"repository":"first"}');
            INSERT INTO tasks VALUES('two', 'goal', '{"repository":"second"}');
        "#,
        )
        .unwrap();
        assert!(repository(&db, "postit").is_err());
        db.execute_batch(r#"INSERT INTO workspace_interpretations VALUES('postit', '{"kind":"work","object":"one"}');"#).unwrap();
        assert_eq!(repository(&db, "postit").unwrap(), ("first".into(), true));
        db.execute_batch(r#"INSERT INTO workspace_interpretations VALUES('postit', '{"kind":"work","object":"two"}');"#).unwrap();
        assert!(repository(&db, "postit").is_err());
    }
}
