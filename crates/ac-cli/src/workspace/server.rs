use super::{
    Result,
    delivery::Mark,
    store,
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
use serde_json::{Value, json};
use std::{
    net::SocketAddr,
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, SystemTime},
};
use tower_http::{
    compression::{Compression, CompressionLayer},
    services::ServeDir,
};

mod clock;
mod drafts;
mod first;
mod fold;
mod headers;
pub(super) mod identity;
mod login;
mod push;
use clock::every;
mod reading;
mod repo_files;
mod sidebar;
mod state;
mod terminal;

pub(super) struct App {
    pub(super) root: PathBuf,
    monitor: std::sync::Mutex<rusqlite::Connection>,
    empty: std::sync::Mutex<Option<(i64, String, String, bool)>>,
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
    let proxy_uid = match std::env::var("AC_IDENTITY_PROXY_UID") {
        Ok(uid) => uid.parse()?,
        Err(_) => 0,
    };
    let overlord = std::env::var("AC_OVERLORD").ok().filter(|b| !b.is_empty());
    let dashboard = overlord
        .clone()
        .zip(Some(terminals.clone()).filter(|s| !s.is_empty()));
    let policy = headers::policy_for(&assets, &dashboard)?;
    let index = std::fs::read(assets.join("index.html"))?;
    let _writer = storage::writer_lock(root)?;
    // Resolve port zero before initializing the journal, markers or duties.
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?;
    let listener = runtime.block_on(tokio::net::TcpListener::bind(address))?;
    let address = listener.local_addr()?;
    let local = format!("http://{address}/agent-company");
    // Some loopback aliases can bind but cannot receive credentials from local clients.
    super::client::validate_endpoint(&local)
        .map_err(|_| "Bind to 127.0.0.1 or [::1] so workspace clients can connect")?;
    store::initialize(root)?;
    let installed = root.join("reply-hook-installed");
    if !installed.exists() {
        std::fs::write(installed, b"reply hook installed\n")?;
    }
    super::credentials::key(root, None)?;
    super::credentials::key(root, Some("administration"))?;
    let state = Arc::new(App {
        monitor: clock::monitor(root)?,
        empty: Default::default(),
        root: root.canonicalize()?,
        origin: origin.into(),
        commander_login: std::env::var("AC_COMMANDER_LOGIN")
            .ok()
            .filter(|login| !login.is_empty()),
        proxy_uid,
        address,
        overlord: dashboard,
        host: std::sync::OnceLock::new(),
        watch: Default::default(),
        started: SystemTime::now(),
        push_lock: Arc::new(std::sync::Mutex::new(())),
        push_generation: std::sync::atomic::AtomicU64::new(0),
        direct: std::sync::Mutex::new(None),
    });
    refresh_markers(&state.root, &local, Mark::Startup)?;
    every(
        1,
        state.clone(),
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
    every(5, state.clone(), "write daily retros", super::retro::tick);
    let login_base = state.overlord.as_ref().map(|(base, _)| base.clone());
    let login_page = (!terminals.is_empty()).then_some(terminals);
    let login_seconds = std::env::var("AC_LOGIN_TICK_SECONDS")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(5);
    every(
        login_seconds,
        state.clone(),
        "resolve login decisions",
        move |store| login::tick(store, login_base.as_deref(), login_page.as_deref()),
    );
    if let Some((base, _)) = state.overlord.clone() {
        let app = state.clone();
        std::thread::spawn(move || {
            loop {
                app.watch.observe(&base);
                std::thread::sleep(Duration::from_secs(2));
            }
        });
    }
    let perf_endpoint = local.clone();
    let mut idle_series = None;
    every(
        2,
        state.clone(),
        "deliver installation evidence",
        move |store| {
            super::perf::tick(store, &perf_endpoint, &mut idle_series)?;
            Ok(None) // An install appends to a file without changing the journal revision.
        },
    );
    super::worker::machines::start(&state.root, overlord.as_deref());
    clock::delivery(&state, overlord, local.clone());
    push::start(state.clone());
    let resume_endpoint = local.clone();
    every(2, state.clone(), "resume waiting workers", move |store| {
        super::worker::resume::configured(store, &resume_endpoint)
    });
    every(
        2,
        state.clone(),
        "apply approved Tailscale access rules",
        super::tailscale::tick,
    );
    clock::landing(&state);
    let silence_endpoint = local.clone();
    let silence_seconds = std::env::var("AC_WORKER_SILENCE_TICK_SECONDS")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(30);
    every(
        silence_seconds,
        state.clone(),
        "return work of silent machines",
        move |store| {
            super::worker::machines::silence::tick(store, &silence_endpoint, silence_seconds)
        },
    );
    every(
        2,
        state.clone(),
        "start workers for fresh work",
        move |store| super::worker::seat::configured(store, &local),
    );
    let api = Router::new()
        .route(
            "/state",
            get(state::snapshot).layer(CompressionLayer::new()),
        )
        .route("/sidebar", get(sidebar::snapshot))
        .route("/reach", get(sidebar::reach))
        .route("/quotas", get(sidebar::quotas))
        .route("/usage", get(sidebar::usage))
        .route("/worker-facts", get(super::worker::machines::serve_facts))
        .route("/heard", get(heard))
        .route("/terminal-open", post(terminal::open))
        .route("/conversation-fold", put(fold::save))
        .route("/repo-files", get(repo_files::list))
        .route("/repo-file", get(repo_files::read))
        .route("/question-context", get(question_context))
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
        .route("/wiki/{id}", get(super::wiki::read))
        .route("/wiki/{id}/read", put(reading::record))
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
    let files = ServeDir::new(assets).fallback(get(move |headers| page(index.clone(), headers)));
    let app = Router::new()
        .nest("/agent-company/api", api)
        .nest_service("/agent-company", Compression::new(files))
        .layer(middleware::from_fn_with_state(policy, headers::apply));
    runtime.block_on(async {
        println!("Workspace listening on {address} at /agent-company; browser origin {origin}");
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
    if super::worker::machines::silence::heard_due(&actor) {
        let (root, session) = (app.root.clone(), actor.clone());
        let recorded = tokio::task::spawn_blocking(move || {
            super::worker::machines::silence::heard_session(&root, &session)
                .map_err(|error| error.to_string())
        })
        .await
        .map_err(|error| error.to_string())
        .and_then(|recorded| recorded);
        if let Err(error) = recorded {
            return (
                StatusCode::SERVICE_UNAVAILABLE,
                Json(json!({"error":format!("The workspace could not record that this session was heard; retry. {error}")})),
            )
                .into_response();
        }
    }
    request.extensions_mut().insert(Actor(actor));
    next.run(request).await
}

async fn heard(Extension(actor): Extension<Actor>) -> Json<Value> {
    Json(json!({"session": actor.0}))
}

pub fn same_origin(origin: &str, headers: &axum::http::HeaderMap) -> bool {
    !headers.contains_key("origin")
        || headers.get("origin").and_then(|v| v.to_str().ok()) == Some(origin)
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
        refresh_markers(&app.root, &local, Mark::Refresh).map_err(|e| store::ReceiptUncertain(
            format!("Request committed but hook marker refresh failed ({e}); retry the identical request.")))?;
        Ok(receipt)
    })
    .await
}

fn refresh_markers(root: &Path, endpoint: &str, scope: Mark<'_>) -> Result<()> {
    let db = storage::read_database(&root.join("journal.sqlite3"))?;
    let (_, marked) = super::delivery::mark(&db, root, endpoint, scope)?;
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
    blocking(move || app.replies(actor.0, provider, peer_replies)).await
}

#[derive(serde::Deserialize)]
struct QuestionContext {
    thread: String,
}

async fn question_context(
    State(app): State<Arc<App>>,
    Extension(actor): Extension<Actor>,
    Query(QuestionContext { thread }): Query<QuestionContext>,
) -> ApiResult {
    blocking(move || {
        use super::conversation::{latest_question, question};
        crate::journal::store::validate_key(&thread)?;
        let mut db = storage::read_database(&app.root.join("journal.sqlite3"))?;
        let tx = db.transaction()?;
        store::schema(&tx)?;
        let basis = super::threads::basis(&tx, &thread)?;
        // Any earlier unanswered, unwithdrawn question has a successor.
        let id = latest_question(&tx, &thread)?;
        let state = id
            .as_deref()
            .map(|k| question(&tx, k, Some(&actor.0)).map(|q| q.state))
            .transpose()?;
        Ok(json!({"basis":basis, "id":id, "state":state}))
    })
    .await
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
                if e.is::<store::ReceiptUncertain>()
                    || matches!(
                        e.downcast_ref::<rusqlite::Error>()
                            .and_then(rusqlite::Error::sqlite_error_code),
                        Some(
                            rusqlite::ErrorCode::DatabaseBusy | rusqlite::ErrorCode::DatabaseLocked
                        )
                    )
                {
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
