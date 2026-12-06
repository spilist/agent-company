use super::{RootView, State as Files, sessions, stream, types::*};
use axum::{
    Json, Router,
    body::Body,
    extract::{Path, Query, State},
    http::{HeaderMap, HeaderValue, Request, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use serde::Deserialize;
use std::sync::Arc;

#[derive(Deserialize)]
struct Selection {
    root: String,
    #[serde(default)]
    path: String,
    version: Option<String>,
    cursor: Option<String>,
    view: Option<String>,
}
impl Selection {
    fn reference(&self) -> FileRef {
        FileRef {
            root: self.root.clone(),
            path: self.path.clone(),
        }
    }
}
#[derive(Deserialize)]
struct Reference {
    reference: String,
}
#[derive(Deserialize)]
struct Content {
    #[serde(default)]
    path: String,
    version: Option<String>,
    #[serde(default)]
    download: bool,
}

pub fn router(files: Arc<Files>) -> Router {
    Router::new()
        .route("/roots", get(roots))
        .route("/entry", get(entry))
        .route("/resolve", get(resolve))
        .route("/list", get(list))
        .route("/text", get(text))
        .route("/session", post(session))
        .route("/view/{view}/{root}", get(bytes))
        .with_state(files)
}

fn bearer<'a>(files: &Files, headers: &'a HeaderMap) -> Result<(String, &'a str)> {
    if !super::super::server::same_origin(&files.origin, headers) {
        return Err(Error::denied());
    }
    let token = super::super::credentials::bearer(headers).ok_or_else(Error::auth)?;
    let actor =
        super::super::credentials::authenticate(&files.store, token).ok_or_else(Error::auth)?;
    Ok((actor, token))
}

async fn roots(
    State(files): State<Arc<Files>>,
    headers: HeaderMap,
) -> Result<Json<serde_json::Value>> {
    bearer(&files, &headers)?;
    Ok(Json(
        serde_json::json!({"host":files.host,"epoch":files.epoch,"roots":files.roots.iter().map(|r| RootView { id:&r.id,label:&r.label,path:&r.path,kind:if r.basename.is_some() { "file" } else { "directory" } }).collect::<Vec<_>>(),"rules":super::RULES}),
    ))
}
async fn entry(
    State(files): State<Arc<Files>>,
    headers: HeaderMap,
    Query(q): Query<Selection>,
) -> Result<Json<Entry>> {
    bearer(&files, &headers)?;
    blocking(move || files.observe_entry(&q.reference()))
        .await
        .map(Json)
}
async fn resolve(
    State(files): State<Arc<Files>>,
    headers: HeaderMap,
    Query(q): Query<Reference>,
) -> Result<Json<Entry>> {
    bearer(&files, &headers)?;
    blocking(move || files.resolve(&q.reference))
        .await
        .map(Json)
}
async fn list(
    State(files): State<Arc<Files>>,
    headers: HeaderMap,
    Query(q): Query<Selection>,
) -> Result<Json<super::Listing>> {
    let (actor, _) = bearer(&files, &headers)?;
    blocking(move || files.list(&actor, &q.reference(), q.cursor.as_deref()))
        .await
        .map(Json)
}
async fn text(
    State(files): State<Arc<Files>>,
    headers: HeaderMap,
    Query(q): Query<Selection>,
) -> Result<Json<super::TextView>> {
    let (actor, credential) = bearer(&files, &headers)?;
    let view = q.view.clone().ok_or_else(Error::auth)?;
    files
        .sessions
        .lock()
        .map_err(|_| Error::unavailable())?
        .owned(&view, &actor, credential, now())?;
    blocking(move || files.text(&q.reference(), q.version.as_deref(), &view))
        .await
        .map(Json)
}
async fn session(
    State(files): State<Arc<Files>>,
    headers: HeaderMap,
    Json(command): Json<sessions::Command>,
) -> Result<Response> {
    let (actor, credential) = bearer(&files, &headers)?;
    let (receipt, cookie) = files
        .sessions
        .lock()
        .map_err(|_| Error::unavailable())?
        .apply(&files.epoch, &actor, credential, command, now())?;
    let mut response = Json(receipt).into_response();
    if let Some(cookie) = cookie {
        response.headers_mut().insert(
            "set-cookie",
            HeaderValue::from_str(&cookie).map_err(|_| Error::unavailable())?,
        );
    }
    Ok(response)
}
async fn bytes(
    State(files): State<Arc<Files>>,
    Path((view, root)): Path<(String, String)>,
    Query(q): Query<Content>,
    request: Request<Body>,
) -> Result<Response> {
    let headers = request.headers();
    if !super::super::server::same_origin(&files.origin, headers)
        || headers
            .get("sec-fetch-site")
            .and_then(|v| v.to_str().ok())
            .is_some_and(|v| !matches!(v, "same-origin" | "none"))
    {
        return Err(Error::denied());
    }
    files
        .sessions
        .lock()
        .map_err(|_| Error::unavailable())?
        .authenticate(&view, headers, &files.store, now())?;
    let opened =
        blocking(move || files.content(&FileRef { root, path: q.path }, q.version.as_deref()))
            .await?;
    stream::respond(opened.file, &opened.entry, q.download, request).await
}
async fn blocking<T: Send + 'static>(
    operation: impl FnOnce() -> Result<T> + Send + 'static,
) -> Result<T> {
    tokio::task::spawn_blocking(operation).await.map_err(|_| {
        Error::new(
            StatusCode::INTERNAL_SERVER_ERROR,
            "unavailable",
            "File observation failed.",
        )
    })?
}
