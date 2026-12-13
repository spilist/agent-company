use super::{
    Result, store,
    types::{ClientRequest, Request},
};
use crate::storage;
use axum::{
    Json, Router,
    body::{Body, Bytes},
    extract::{DefaultBodyLimit, Extension, Query, State},
    http::{HeaderValue, Request as HttpRequest, StatusCode},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{get, post, put},
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    net::SocketAddr,
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, SystemTime},
};
use tower_http::{compression::CompressionLayer, services::ServeDir};

mod clock;
mod drafts;
mod fold;
pub(super) mod identity;
mod push;
use clock::every;
mod repo_files;
mod sidebar;
mod terminal;

pub(super) struct App {
    pub(super) root: PathBuf,
    origin: String,
    commander_login: Option<String>,
    proxy_uid: u32,
    address: SocketAddr,
    overlord: Option<(String, String)>,
    host: std::sync::OnceLock<String>,
    watch: super::delivery::Watch,
    started: SystemTime,
    push_lock: Arc<std::sync::Mutex<()>>,
    push_generation: std::sync::atomic::AtomicU64,
    direct: std::sync::Mutex<Option<Arc<super::push::direct::Direct>>>,
}

#[derive(Clone)]
pub(super) struct Actor(pub(super) String);
#[derive(Deserialize)]
struct Selection {
    session: Option<String>,
}
pub(super) type ApiResult = std::result::Result<Json<Value>, (StatusCode, Json<Value>)>;

pub fn serve(root: &Path, assets: &Path, address: &str, origin: &str) -> Result<()> {
    let address: SocketAddr = address.parse()?;
    if !address.ip().is_loopback() {
        return Err("Bind to a loopback address and use a tailnet-only reverse proxy".into());
    }
    let terminals = std::env::var("AC_OVERLORD_PAGE").unwrap_or_default();
    for (name, origin) in [("Origin", origin), ("AC_OVERLORD_PAGE", &terminals)] {
        if !(identity::exact(origin) || (name != "Origin" && origin.is_empty())) {
            return Err(format!("{name} must be an exact HTTPS origin or loopback HTTP origin, without a trailing slash or path").into());
        }
    }
    let assets = assets.canonicalize()?;
    if !assets.join("index.html").is_file() {
        return Err("Build the SvelteKit workspace assets before serving".into());
    }
    let _writer = storage::writer_lock(root)?;
    store::initialize(root)?;
    let installed = root.join("reply-hook-installed");
    if !installed.exists() {
        std::fs::write(installed, b"reply hook installed\n")?;
    }
    super::credentials::key(root, None)?;
    super::credentials::key(root, Some("administration"))?;
    let state = Arc::new(App {
        root: root.canonicalize()?,
        origin: origin.into(),
        commander_login: std::env::var("AC_COMMANDER_LOGIN")
            .ok()
            .filter(|login| !login.is_empty()),
        proxy_uid: match std::env::var("AC_IDENTITY_PROXY_UID") {
            Ok(uid) => uid.parse()?,
            Err(_) => 0,
        },
        address,
        overlord: std::env::var("AC_OVERLORD")
            .ok()
            .zip(Some(terminals))
            .filter(|(base, page)| !base.is_empty() && !page.is_empty()),
        host: std::sync::OnceLock::new(),
        watch: Default::default(),
        started: SystemTime::now(),
        push_lock: Arc::new(std::sync::Mutex::new(())),
        push_generation: std::sync::atomic::AtomicU64::new(0),
        direct: std::sync::Mutex::new(None),
    });
    every(
        1,
        state.root.clone(),
        "settle occurrences and run due schedules",
        move |store| {
            let settled = super::duty::tick(store)?;
            let due = super::schedule::tick(store)?;
            match (settled, due) {
                (None, _) | (_, None) => Ok(None),
                (Some(settle), Some(run)) => Ok(Some(settle.min(run))),
            }
        },
    );
    every(
        5,
        state.root.clone(),
        "write daily retros",
        super::retro::tick,
    );
    let overlord: Option<String> = std::env::var("AC_OVERLORD").ok().filter(|b| !b.is_empty());
    if let Some((base, _)) = state.overlord.clone() {
        let app = state.clone();
        std::thread::spawn(move || {
            loop {
                app.watch.observe(&base);
                std::thread::sleep(Duration::from_secs(2));
            }
        });
    }
    let local = format!("http://{address}/agent-company");
    refresh_markers(&state.root, &local)?;
    super::worker::machines::start(&state.root, overlord.as_deref());
    clock::delivery(&state.root, overlord, local);
    push::start(state.clone());
    let worker_endpoint = format!("http://{address}/agent-company");
    let resume_endpoint = worker_endpoint.clone();
    every(
        2,
        state.root.clone(),
        "resume waiting workers",
        move |store| super::worker::resume::configured(store, &resume_endpoint),
    );
    clock::landing(&state.root);
    let seat_endpoint = worker_endpoint.clone();
    every(
        2,
        state.root.clone(),
        "start workers for fresh work",
        move |store| super::worker::seat::configured(store, &seat_endpoint),
    );
    let policy = HeaderValue::from_str(&policy(&state.overlord, &script_hashes(&assets)?))?;
    let api = Router::new()
        .route("/state", get(snapshot).layer(CompressionLayer::new()))
        .route("/sidebar", get(sidebar::snapshot))
        .route("/quotas", get(sidebar::quotas))
        .route("/terminal-open", post(terminal::open))
        .route("/conversation-fold", put(fold::save))
        .route("/repo-files", get(repo_files::list))
        .route("/repo-file", get(repo_files::read))
        .route("/commands", post(command))
        .route("/push/vapid", get(push::vapid))
        .route(
            "/push/settings/{id}",
            get(push::settings).put(push::save).delete(push::forget),
        )
        .route("/hook-claims", post(hook_claim))
        .route("/hook-replies", post(hook_replies))
        .route("/drafts/{id}", put(drafts::keep).delete(drafts::remove))
        .route("/source-observations/{id}", get(source_observation))
        .route("/evidence/{id}", get(super::evidence::read))
        .route("/wiki/{id}", get(document))
        .route(
            "/images",
            post(image_upload).layer(DefaultBodyLimit::max(super::images::LIMIT)),
        )
        .route("/images/{id}", get(image_read))
        .layer(DefaultBodyLimit::max(256 * 1024))
        .layer(middleware::from_fn_with_state(state.clone(), authenticate))
        .route("/identity", get(identity::identity))
        .route(
            "/{*other}",
            axum::routing::any(|| async { StatusCode::NOT_FOUND }),
        )
        .with_state(state);
    let index = std::fs::read(assets.join("index.html"))?;
    let app = Router::new()
        .nest("/agent-company/api", api)
        .nest_service(
            "/agent-company",
            ServeDir::new(&assets).fallback(get(move |headers| page(index.clone(), headers))),
        )
        .layer(middleware::from_fn_with_state(policy, headers));
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?;
    runtime.block_on(async {
        let listener = tokio::net::TcpListener::bind(address).await?;
        println!(
            "Workspace listening on {} at /agent-company; browser origin {origin}",
            listener.local_addr()?
        );
        axum::serve(
            listener,
            app.into_make_service_with_connect_info::<SocketAddr>(),
        )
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

/// The page's security policy; fonts come from the page itself and from overlord's origin, when one is configured.
fn script_hashes(assets: &Path) -> std::io::Result<String> {
    let mut hashes = Vec::new();
    for page in ["index.html", "design/index.html"] {
        let html = match std::fs::read_to_string(assets.join(page)) {
            Ok(html) => html,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound && page != "index.html" => {
                continue;
            }
            Err(error) => return Err(error),
        };
        if let Some((_, rest)) = html.split_once("content=\"script-src ")
            && let Some((directives, _)) = rest.split_once('"')
        {
            for word in directives.split_whitespace() {
                if let Some(hash) = word
                    .strip_prefix("'sha256-")
                    .and_then(|s| s.strip_suffix('\''))
                    && hash.len() == 44
                    && hash
                        .bytes()
                        .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'+' | b'/' | b'='))
                {
                    hashes.push(format!(" 'sha256-{hash}'"));
                }
            }
        }
    }
    Ok(hashes.concat())
}

fn policy(overlord: &Option<(String, String)>, hashes: &str) -> String {
    let fonts = match overlord {
        Some((_, page)) if !page.is_empty() => format!("font-src 'self' {page}; "),
        _ => String::new(),
    };
    format!(
        "default-src 'self'; script-src 'self'{hashes}; style-src 'self' 'unsafe-inline'; img-src 'self' blob:; {fonts}connect-src 'self'; object-src 'none'; frame-ancestors 'none'; base-uri 'self'"
    )
}

async fn headers(
    State(policy): State<HeaderValue>,
    request: HttpRequest<Body>,
    next: Next,
) -> Response {
    let mut response = next.run(request).await;
    let headers = response.headers_mut();
    for (name, value) in [
        ("cache-control", "no-store"),
        ("x-content-type-options", "nosniff"),
        ("referrer-policy", "no-referrer"),
        ("x-frame-options", "DENY"),
    ] {
        headers.insert(name, HeaderValue::from_static(value));
    }
    headers.insert("content-security-policy", policy);
    response
}

async fn page(index: Vec<u8>, headers: axum::http::HeaderMap) -> Response {
    let accept = headers
        .get("accept")
        .and_then(|accept| accept.to_str().ok());
    if accept.is_some_and(|accept| accept.contains("text/html")) {
        axum::response::Html(index).into_response()
    } else {
        StatusCode::NOT_FOUND.into_response()
    }
}

async fn snapshot(
    State(app): State<Arc<App>>,
    Extension(actor): Extension<Actor>,
    Query(selection): Query<Selection>,
    headers: axum::http::HeaderMap,
) -> std::result::Result<Response, (StatusCode, Json<Value>)> {
    let board = headers.get("ac-view").is_some_and(|v| v == "board");
    let known = headers.get("if-none-match").cloned();
    let Json(mut answer) = blocking(move || {
        if let Some((base, _)) = &app.overlord
            && app.host.get().is_none()
            && let Ok(host) = super::delivery::host(base)
        {
            let _ = app.host.set(host);
        }
        let overlord = app.overlord.as_ref().zip(app.host.get());
        let panes = overlord.map_or_else(Vec::new, |_| app.watch.panes());
        let session = selection.session.as_deref();
        let chosen = super::delivery::chosen(&app.root, &panes)?;
        let view = format!(
            "{:?}{}{session:?}{overlord:?}{chosen:?}{board}",
            app.started, actor.0
        );
        let tag = format!("\"{}\"", store::tag(&app.root, &view)?);
        if known.is_some_and(|known| known.to_str().is_ok_and(|known| known.contains(&tag))) {
            return Ok(json!({"tag": tag}));
        }
        let mut shown = store::show(&app.root, session, Some(&actor.0))?;
        // Avoid materializing the audit trail and cited transcripts as JSON for the board.
        let missions = board.then(|| {
            shown.journal.entries.clear();
            std::mem::take(&mut shown.journal.missions)
        });
        let mut view = serde_json::to_value(&shown)?;
        if let Some(missions) = missions {
            let journal = view["journal"].as_object_mut().ok_or("Missing journal")?;
            journal.remove("entries");
            journal.insert(
                "missions".into(),
                Value::Array(
                    missions
                        .into_iter()
                        .map(|m| {
                            let revisions: Vec<_> = m
                                .revisions
                                .into_iter()
                                .map(|r| json!({"title":r.title}))
                                .collect();
                            json!({"id":m.id,"revisions":revisions})
                        })
                        .collect(),
                ),
            );
        }
        if let Some(((_, page), host)) = overlord {
            view["files"] = json!(format!("{page}/f/{host}"));
            view["overlord"] = json!(page);
            for thread in &shown.threads {
                if let Some(pane) = chosen.get(&thread.thread.id) {
                    view["panes"][&thread.thread.id] = json!({"host":host,"pane":pane});
                }
            }
        }
        fold::annotate(&app.root, &actor.0, &mut view)?;
        view["terminal_openings"] = terminal::all(&app.root, &shown.threads)?;
        let mut answer = json!({"tag": tag});
        answer["view"] = view;
        Ok(answer)
    })
    .await?;
    let etag = answer["tag"].as_str().unwrap_or_default().to_owned();
    let tag = [("etag", etag), ("vary", "AC-View".into())];
    Ok(match answer.get_mut("view") {
        Some(view) => (tag, Json(view.take())).into_response(),
        None => (StatusCode::NOT_MODIFIED, tag).into_response(),
    })
}

async fn command(
    State(app): State<Arc<App>>,
    Extension(actor): Extension<Actor>,
    headers: axum::http::HeaderMap,
    Json(input): Json<ClientRequest>,
) -> ApiResult {
    blocking(move || {
        super::credentials::acting(&app.root, &headers, &actor.0, input.acting.as_deref())?;
        let receipt = store::apply(
            &app.root,
            &Request {
                key: input.key,
                actor: actor.0,
                acting: input.acting,
                command: input.command,
            },
            "authenticated_workspace",
        )?;
        let local = format!("http://{}/agent-company", app.address);
        refresh_markers(&app.root, &local).map_err(|e| store::ReceiptUncertain(
            format!("Request committed but hook marker refresh failed ({e}); retry the identical request.")))?;
        Ok(receipt)
    })
    .await
}

fn refresh_markers(root: &Path, endpoint: &str) -> Result<()> {
    let db = storage::read_database(&root.join("journal.sqlite3"))?;
    let (_, marked) = super::delivery::mark(&db, root, endpoint)?;
    if super::lifecycle::main_session(&db)?.is_some() && !marked {
        return Err("The main session's hook marker could not be written".into());
    }
    Ok(())
}

async fn hook_claim(
    State(app): State<Arc<App>>,
    Extension(actor): Extension<Actor>,
    Json(claim): Json<Value>,
) -> ApiResult {
    let session = claim["session"].as_str().unwrap_or_default().to_owned();
    blocking(move || super::delivery::hand(&app.root, &actor.0, &session)).await
}

async fn hook_replies(
    State(app): State<Arc<App>>,
    Extension(actor): Extension<Actor>,
    Json(claim): Json<Value>,
) -> ApiResult {
    let provider = claim["session"].as_str().unwrap_or_default().to_owned();
    let peer_replies = claim["peer_replies"] == true;
    blocking(move || super::delivery::replies(&app.root, &actor.0, &provider, peer_replies)).await
}

async fn source_observation(
    State(app): State<Arc<App>>,
    Extension(actor): Extension<Actor>,
    axum::extract::Path(id): axum::extract::Path<String>,
) -> ApiResult {
    blocking(move || {
        if actor.0 != "commander" { return Err("Only the authenticated commander can read source attestations".into()); }
        crate::journal::store::validate_key(&id)?;
        let db = storage::read_database(&app.root.join("journal.sqlite3"))?;
        db.query_row("SELECT session,event,snapshot,content_digest,kind,actor,CASE WHEN octet_length(evidence)<=262144 THEN evidence END,recorded_at FROM workspace_source_observations WHERE id=?1", [&id], |r| {
            let evidence: Option<String> = r.get(6)?;
            Ok((r.get::<_, String>(0)?,r.get::<_, String>(1)?,r.get::<_, String>(2)?,r.get::<_, String>(3)?,r.get::<_, String>(4)?,r.get::<_, String>(5)?,evidence,r.get::<_, String>(7)?))
        }).map_err(Into::into).and_then(|(session,event,snapshot,content_digest,kind,actor,evidence,recorded_at)| Ok(json!({
            "id":id,"source":{"session":session,"event":event,"snapshot":snapshot},"content_digest":content_digest,
            "kind":kind,"actor":actor,"evidence":serde_json::from_str::<Value>(&evidence.ok_or("Attestation evidence exceeds read limit")?)?,"recorded_at":recorded_at,
            "selection":"unknown","authority_effect":"none; source enforcement is not enabled"
        })))
    }).await
}

pub(super) async fn blocking(action: impl FnOnce() -> Result<Value> + Send + 'static) -> ApiResult {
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

#[cfg(test)]
mod tests;
