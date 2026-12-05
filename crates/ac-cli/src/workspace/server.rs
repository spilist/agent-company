use super::{
    Result, store,
    types::{Command, Request},
};
use crate::storage;
use axum::{
    Json, Router,
    body::Body,
    extract::{DefaultBodyLimit, State},
    http::{HeaderMap, HeaderValue, Request as HttpRequest, StatusCode, Uri},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    net::SocketAddr,
    path::{Path, PathBuf},
    sync::Arc,
};
use tower_http::services::ServeDir;

struct App {
    root: PathBuf,
    origin: String,
    key_digest: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WebRequest {
    key: String,
    command: Command,
}

type ApiResult = std::result::Result<Json<Value>, (StatusCode, Json<Value>)>;

pub fn key(root: &Path) -> Result<String> {
    storage::create_directory(root)?;
    let path = root.join("commander.key");
    if !path.exists() {
        let mut bytes = [0u8; 32];
        getrandom::fill(&mut bytes).map_err(|e| format!("Cannot generate access key: {e}"))?;
        let value: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
        let mut file = tempfile::NamedTempFile::new_in(root)?;
        file.write_all(value.as_bytes())?;
        file.as_file().sync_all()?;
        match file.persist_noclobber(&path) {
            Ok(_) => fs::File::open(root)?.sync_all()?,
            Err(e) if e.error.kind() == std::io::ErrorKind::AlreadyExists => (),
            Err(e) => return Err(e.into()),
        }
    }
    let value = fs::read_to_string(path)?;
    if value.len() != 64 || !value.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(
            "Invalid commander key file; restore or rotate it with the server stopped".into(),
        );
    }
    Ok(value)
}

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
    store::initialize(root)?;
    let state = Arc::new(App {
        root: root.canonicalize()?,
        origin: origin.into(),
        key_digest: storage::digest(key(root)?.as_bytes()),
    });
    let api = Router::new()
        .route("/state", get(snapshot))
        .route("/commands", post(command))
        .route("/wiki/{id}", get(document))
        .layer(DefaultBodyLimit::max(256 * 1024))
        .layer(middleware::from_fn_with_state(state.clone(), authenticate))
        .with_state(state);
    let app = Router::new()
        .nest("/agent-company/api", api)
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
    request: HttpRequest<Body>,
    next: Next,
) -> Response {
    let bearer = request
        .headers()
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "));
    if !bearer.is_some_and(|token| storage::digest(token.as_bytes()) == app.key_digest) {
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({"error":"Enter the commander access key to connect."})),
        )
            .into_response();
    }
    let origin = request
        .headers()
        .get("origin")
        .and_then(|v| v.to_str().ok());
    if (request.method() != "GET" && origin != Some(app.origin.as_str()))
        || origin.is_some_and(|v| v != app.origin)
    {
        return (
            StatusCode::FORBIDDEN,
            Json(json!({"error":"The browser origin must match the configured workspace origin."})),
        )
            .into_response();
    }
    next.run(request).await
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
            "default-src 'self'; script-src 'self' 'unsafe-inline'; style-src 'self' 'unsafe-inline'; connect-src 'self'; object-src 'none'; frame-ancestors 'none'; base-uri 'self'",
        ),
    ] {
        headers.insert(name, HeaderValue::from_static(value));
    }
    response
}

async fn snapshot(State(app): State<Arc<App>>) -> ApiResult {
    blocking(move || serde_json::to_value(store::show(&app.root, None)?).map_err(Into::into)).await
}

async fn command(
    State(app): State<Arc<App>>,
    _: HeaderMap,
    Json(input): Json<WebRequest>,
) -> ApiResult {
    blocking(move || {
        store::apply(
            &app.root,
            &Request {
                key: input.key,
                actor: "commander".into(),
                command: input.command,
            },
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
