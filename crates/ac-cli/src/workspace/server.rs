use super::{
    Result, store,
    types::{ClientRequest, Request},
};
use crate::storage;
use axum::{
    Json, Router,
    body::{Body, Bytes},
    extract::{DefaultBodyLimit, Extension, Query, State},
    http::{HeaderValue, Request as HttpRequest, StatusCode, Uri},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    net::SocketAddr,
    path::{Path, PathBuf},
    sync::Arc,
};
use tower_http::services::ServeDir;

struct App {
    root: PathBuf,
    origin: String,
}

#[derive(Clone)]
struct Actor(String);
#[derive(Deserialize)]
struct Selection {
    session: Option<String>,
}
type ApiResult = std::result::Result<Json<Value>, (StatusCode, Json<Value>)>;

pub fn serve(root: &Path, assets: &Path, address: &str, origin: &str) -> Result<()> {
    let address: SocketAddr = address.parse()?;
    if !address.ip().is_loopback() {
        return Err("Bind to a loopback address and use a tailnet-only reverse proxy".into());
    }
    let uri: Uri = origin.parse()?;
    if uri.authority().is_none()
        || uri.path() != "/"
        || uri.query().is_some()
        || !(uri.scheme_str() == Some("https")
            || (uri.scheme_str() == Some("http")
                && matches!(uri.host(), Some("localhost" | "127.0.0.1" | "[::1]"))))
        || origin.ends_with('/')
    {
        return Err("Origin must be an exact HTTPS origin or loopback HTTP origin, without a trailing slash or path".into());
    }
    let assets = assets.canonicalize()?;
    if !assets.join("index.html").is_file() {
        return Err("Build the SvelteKit workspace assets before serving".into());
    }
    let _writer = storage::writer_lock(root)?;
    store::initialize(root)?;
    super::credentials::key(root, None)?;
    let state = Arc::new(App {
        root: root.canonicalize()?,
        origin: origin.into(),
    });
    let file_config = std::env::var_os("AC_FILES_CONFIG").map(PathBuf::from);
    let files = Arc::new(super::files::State::load(
        root,
        origin,
        file_config.as_deref(),
    )?);
    let api = Router::new()
        .route("/state", get(snapshot))
        .route("/commands", post(command))
        .route("/delivery", post(delivery))
        .route("/delivery/{id}", get(delivery_read))
        .route("/wiki/{id}", get(document))
        .route(
            "/images",
            post(image_upload).layer(DefaultBodyLimit::max(super::images::LIMIT)),
        )
        .route("/images/{id}", get(image_read))
        .layer(DefaultBodyLimit::max(256 * 1024))
        .layer(middleware::from_fn_with_state(state.clone(), authenticate))
        .with_state(state);
    let app = Router::new()
        .nest("/agent-company/api", api)
        .nest("/agent-company/api/files", super::files::router(files))
        .nest_service("/agent-company", ServeDir::new(assets))
        .layer(middleware::from_fn(headers));
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?;
    runtime.block_on(async {
        let listener = tokio::net::TcpListener::bind(address).await?;
        println!(
            "Workspace listening on {} at /agent-company; browser origin {origin}",
            listener.local_addr()?
        );
        axum::serve(listener, app)
            .with_graceful_shutdown(async {
                let _ = tokio::signal::ctrl_c().await;
            })
            .await
    })?;
    Ok(())
}

async fn authenticate(
    State(app): State<Arc<App>>,
    mut request: HttpRequest<Body>,
    next: Next,
) -> Response {
    let bearer = super::credentials::bearer(request.headers());
    let Some(actor) = bearer.and_then(|token| super::credentials::authenticate(&app.root, token))
    else {
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({"error":"Enter a valid workspace access credential to connect."})),
        )
            .into_response();
    };
    if !same_origin(&app.origin, request.headers()) {
        return (
            StatusCode::FORBIDDEN,
            Json(json!({"error":"The browser origin must match the configured workspace origin."})),
        )
            .into_response();
    }
    request.extensions_mut().insert(Actor(actor));
    next.run(request).await
}

pub fn same_origin(origin: &str, headers: &axum::http::HeaderMap) -> bool {
    !headers.contains_key("origin")
        || headers.get("origin").and_then(|v| v.to_str().ok()) == Some(origin)
}

async fn headers(request: HttpRequest<Body>, next: Next) -> Response {
    let mut response = next.run(request).await;
    let headers = response.headers_mut();
    for (name, value) in [
        ("cache-control", "no-store"),
        ("x-content-type-options", "nosniff"),
        ("referrer-policy", "no-referrer"),
        ("x-frame-options", "DENY"),
        (
            "content-security-policy",
            "default-src 'self'; script-src 'self' 'unsafe-inline'; style-src 'self' 'unsafe-inline'; img-src 'self' blob:; connect-src 'self'; object-src 'none'; frame-ancestors 'none'; base-uri 'self'",
        ),
    ] {
        if name != "content-security-policy" || !headers.contains_key(name) {
            headers.insert(name, HeaderValue::from_static(value));
        }
    }
    response
}

async fn snapshot(
    State(app): State<Arc<App>>,
    Extension(actor): Extension<Actor>,
    Query(selection): Query<Selection>,
) -> ApiResult {
    blocking(move || {
        let mut view = store::show(&app.root, selection.session.as_deref())?;
        view.actor = Some(actor.0);
        Ok(serde_json::to_value(view)?)
    })
    .await
}

async fn command(
    State(app): State<Arc<App>>,
    Extension(actor): Extension<Actor>,
    Json(input): Json<ClientRequest>,
) -> ApiResult {
    blocking(move || {
        store::apply(
            &app.root,
            &Request {
                key: input.key,
                actor: actor.0,
                command: input.command,
            },
            "authenticated_workspace",
        )
    })
    .await
}

async fn blocking(action: impl FnOnce() -> Result<Value> + Send + 'static) -> ApiResult {
    tokio::task::spawn_blocking(move || {
        action().map(Json).map_err(|e| {
            (
                if e.downcast_ref::<store::ReceiptUncertain>().is_some() {
                    StatusCode::SERVICE_UNAVAILABLE
                } else {
                    StatusCode::CONFLICT
                },
                Json(json!({"error":e.to_string()})),
            )
        })
    })
    .await
    .map_err(|e| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({"error":e.to_string()})),
        )
    })?
}

async fn document(
    State(app): State<Arc<App>>,
    axum::extract::Path(id): axum::extract::Path<String>,
) -> ApiResult {
    blocking(move || Ok(json!({"content":super::wiki::download(&app.root,&id)?}))).await
}

async fn image_upload(
    State(app): State<Arc<App>>,
    Extension(actor): Extension<Actor>,
    bytes: Bytes,
) -> ApiResult {
    blocking(move || super::images::upload(&app.root, &actor.0, &bytes)).await
}

async fn image_read(
    State(app): State<Arc<App>>,
    axum::extract::Path(id): axum::extract::Path<String>,
) -> Response {
    match tokio::task::spawn_blocking(move || {
        super::images::read(&app.root, &id).map_err(|e| e.to_string())
    })
    .await
    {
        Ok(Ok((mime, bytes))) => ([("content-type", mime)], bytes).into_response(),
        Ok(Err(error)) => (StatusCode::CONFLICT, Json(json!({"error":error}))).into_response(),
        Err(_) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({"error":"Image read unavailable"})),
        )
            .into_response(),
    }
}

async fn delivery(
    State(app): State<Arc<App>>,
    Extension(actor): Extension<Actor>,
    Json(input): Json<super::delivery::Request>,
) -> ApiResult {
    blocking(move || super::delivery::apply(&app.root, &actor.0, &input)).await
}

async fn delivery_read(
    State(app): State<Arc<App>>,
    Extension(actor): Extension<Actor>,
    axum::extract::Path(id): axum::extract::Path<String>,
) -> ApiResult {
    blocking(move || super::delivery::read(&app.root, &actor.0, &id)).await
}
