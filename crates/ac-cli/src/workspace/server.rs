use super::{
    Result,
    delivery::Mark,
    landing, session_list, store,
    types::{ClientRequest, Request},
    uncertain,
};
use crate::storage;
use axum::{
    Json, Router,
    body::{Body, Bytes},
    extract::{DefaultBodyLimit, Extension, Query, State},
    http::{HeaderMap, HeaderValue, Request as HttpRequest, StatusCode},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{get, post, put},
};
use serde_json::{Value, json};
use std::{net::SocketAddr, path::Path, sync::Arc, time::SystemTime};
use tower_http::{
    compression::{Compression, CompressionLayer},
    services::ServeDir,
};

mod app;
mod clock;
mod handler;
use app::{App, CHECKS, endpoint};
use handler::{
    Actor, ApiResult, Failure, blocking, blocking_value, broken, commander, failed, leads, refused,
};
#[cfg(test)]
mod compare_tests;
mod connect;
mod drafts;
mod first;
pub(super) mod headers;
pub(super) mod identity;
mod images;
pub use identity::same_origin;
mod login;
mod push;
use clock::every;
mod reading;
mod repo_files;
pub(super) mod response_perf;
mod share;
mod sidebar;
mod state;
mod views;

const SCHEDULE: super::schedule::Above = super::schedule::Above {
    landing: landing::board::standing,
    starts: super::worker::holdings::starts,
    installed: super::perf::installed_rev,
};

pub fn serve(root: &Path, assets: &Path, address: &str, origin: &str) -> Result<()> {
    let address: SocketAddr = address.parse()?;
    if !address.ip().is_loopback() {
        return Err("Bind to a loopback address and use a tailnet-only reverse proxy".into());
    }
    let local_overlord_page = std::env::var("AC_OVERLORD_PAGE").unwrap_or_default();
    let board_overlord_page = std::env::var("AC_BOARD_OVERLORD_PAGE").unwrap_or_default();
    let terminals = if board_overlord_page.is_empty() {
        local_overlord_page.clone()
    } else {
        board_overlord_page.clone()
    };
    for (name, origin) in [
        ("Origin", origin),
        ("AC_OVERLORD_PAGE", &local_overlord_page),
        ("AC_BOARD_OVERLORD_PAGE", &board_overlord_page),
    ] {
        if !(identity::exact(origin) || (name != "Origin" && origin.is_empty())) {
            return Err(format!("{name} must be an exact HTTPS origin or loopback HTTP origin, without a trailing slash or path").into());
        }
        if name == "AC_BOARD_OVERLORD_PAGE"
            && !origin.is_empty()
            && !origin.parse::<axum::http::Uri>().ok().is_some_and(|uri| {
                uri.scheme_str() == Some("https")
                    && uri.host().is_some_and(|host| {
                        !super::terminal_contract::types::is_loopback_host(host)
                    })
            })
        {
            return Err(
                "AC_BOARD_OVERLORD_PAGE must be a public HTTPS origin for the embedded dashboard"
                    .into(),
            );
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
    let local = endpoint(address);
    // Some loopback aliases can bind but cannot receive credentials from local clients.
    super::delivery::validate_endpoint(&local)
        .map_err(|_| "Bind to 127.0.0.1 or [::1] so workspace clients can connect")?;
    store::initialize(root)?;
    let installed = root.join("reply-hook-installed");
    if !installed.exists() {
        std::fs::write(installed, b"reply hook installed\n")?;
    }
    super::credentials::key(root, None)?;
    super::credentials::key(root, Some("administration"))?;
    let views = views::Views::default();
    let state = Arc::new(App {
        monitor: app::monitor(root)?,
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
        started: SystemTime::now(),
        push_lock: Arc::new(std::sync::Mutex::new(())),
        push_generation: std::sync::atomic::AtomicU64::new(0),
        direct: std::sync::Mutex::new(None),
        share: share::Share::beside(&views),
        views,
    });
    state.mark(Mark::Startup)?;
    every(
        "schedules",
        1,
        state.clone(),
        "settle occurrences and run due schedules",
        move |store| {
            let settled = super::duty::tick(store)?;
            let due = super::schedule::tick(store, &SCHEDULE)?;
            match (settled, due) {
                (None, _) | (_, None) => Ok(None),
                (Some(settle), Some(run)) => Ok(Some(settle.min(run))),
            }
        },
    );
    every(
        "retros",
        5,
        state.clone(),
        "write daily retros",
        super::retro::tick,
    );
    let login_base = state.overlord().map(str::to_owned);
    let login_page = (!terminals.is_empty()).then_some(terminals);
    every(
        "logins",
        5,
        state.clone(),
        "resolve login decisions",
        move |store| login::tick(store, login_base.as_deref(), login_page.as_deref()),
    );
    let perf_endpoint = local.clone();
    let mut idle_series = None;
    every(
        "installations",
        2,
        state.clone(),
        "deliver installation evidence",
        move |store| {
            super::perf::incident::tick(store, &perf_endpoint, &mut idle_series)?;
            Ok(None) // An install appends to a file without changing the journal revision.
        },
    );
    super::worker::machines::start(&state.root, overlord.as_deref());
    clock::delivery(&state, overlord, local.clone());
    every(
        "terminal-words",
        2,
        state.clone(),
        "keep what main heard in its terminal",
        |store| {
            super::terminal::sync::run(store, super::recorded_deliveries, super::delivery::given)
        },
    );
    push::schedule::start(state.clone());
    let resume_endpoint = local.clone();
    clock::every_beside(
        "resume",
        2,
        state.clone(),
        "resume waiting workers",
        move |store| super::worker::resume::configured(store, &resume_endpoint),
    );
    every(
        "tailscale",
        2,
        state.clone(),
        "apply approved Tailscale access rules",
        super::tailscale::tick,
    );
    clock::landing(&state);
    let (kept, opened) = (state.clone(), state.views.clone());
    let monitor = response_perf::Monitor::start(root);
    let api = Router::new()
        .route(
            "/state",
            response_perf::observed(get(state::snapshot), &monitor),
        )
        .route(
            "/response-performance",
            response_perf::report(&monitor, false),
        )
        .route(
            "/response-performance/trend",
            response_perf::report(&monitor, true),
        )
        .route("/sidebar", get(sidebar::snapshot))
        .route("/reach", get(sidebar::reach))
        .route("/connect", get(connect::choices).post(connect::connect))
        .route("/quotas", get(sidebar::quotas))
        .route("/usage", get(sidebar::usage))
        .route("/worker-facts", get(state::worker_facts))
        .route("/answer-read", put(reading::seen))
        .route("/repo-files", get(repo_files::list))
        .route("/repo-file", get(repo_files::read))
        .route("/question-context", get(question_context))
        .route("/find", get(find).layer(CompressionLayer::new()))
        .route("/commands", post(command))
        .route("/push/vapid", get(push::vapid))
        .route(
            "/push/settings/{id}",
            get(push::settings).put(push::save).delete(push::forget),
        )
        .route("/hook-claims", post(hook_claim))
        .route("/hook-replies", post(hook_replies))
        .route("/drafts/{id}", put(drafts::keep).delete(drafts::remove))
        .route("/evidence/{id}", get(reading::evidence))
        .route("/evidence/{id}/table", get(reading::table))
        .route(
            "/proposals/{id}",
            get(reading::read_proposal).layer(CompressionLayer::new()),
        )
        .route("/wiki/{id}", get(reading::read))
        .route("/wiki/{id}/read", put(reading::record))
        .route(
            "/images",
            post(images::upload).layer(DefaultBodyLimit::max(super::images::LIMIT)),
        )
        .route("/images/{id}", get(images::read))
        .layer(DefaultBodyLimit::max(256 * 1024))
        .layer(middleware::from_fn_with_state(state.clone(), authenticate))
        .layer(middleware::from_fn(response_perf::start))
        .route("/identity", get(identity::identity))
        .route(
            "/{*other}",
            axum::routing::any(|| async { StatusCode::NOT_FOUND }),
        )
        .with_state(state);
    let files = ServeDir::new(assets).fallback(get(async move |fields: HeaderMap| {
        if headers::text(&fields, "accept").is_none_or(|accept| !accept.contains("text/html")) {
            return StatusCode::NOT_FOUND.into_response();
        }
        opened.opened();
        axum::response::Html(index).into_response()
    }));
    let app = Router::new()
        .nest("/agent-company/api", api)
        .route(
            "/agent-company/design",
            get(|axum::extract::RawQuery(query)| async move {
                axum::response::Redirect::temporary(&format!(
                    "/agent-company/design/?{}",
                    query.unwrap_or_default()
                ))
            }),
        )
        .nest_service("/agent-company", Compression::new(files))
        .layer(middleware::from_fn_with_state(policy, headers::apply));
    runtime.block_on(async {
        println!("Workspace listening on {address} at /agent-company; browser origin {origin}");
        tokio::spawn(state::follow(kept.clone()));
        tokio::spawn(state::keep_open(kept));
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
    let Some(token) = headers::bearer(request.headers()).map(str::to_owned) else {
        return refused(
            StatusCode::UNAUTHORIZED,
            "Enter a valid workspace access credential to connect.",
        )
        .into_response();
    };
    let origin_ok = same_origin(&app.origin, request.headers());
    let root = app.root.clone();
    let checked = tokio::task::spawn_blocking(move || {
        #[cfg(test)]
        app::test_hooks::observe(&root, "authenticate");
        let actor = match super::credentials::authenticate(&root, &token) {
            Ok(Some(actor)) => actor,
            Ok(None) => {
                return Err(refused(
                    StatusCode::UNAUTHORIZED,
                    "Enter a valid workspace access credential to connect.",
                ));
            }
            Err(error) => {
                eprintln!("workspace credential unread: {error}");
                return Err(refused(
                    StatusCode::SERVICE_UNAVAILABLE,
                    "The access key could not be checked; try again.",
                ));
            }
        };
        if !origin_ok {
            return Err(refused(
                StatusCode::FORBIDDEN,
                "The browser origin must match the configured workspace origin.",
            ));
        }
        match super::authority::shut(&root, &actor) {
            Ok(false) => Ok(actor),
            Ok(true) => Err(refused(StatusCode::FORBIDDEN, super::authority::SHUT)),
            Err(error) => {
                eprintln!("workspace session authority unread: {error}");
                Err(refused(
                    StatusCode::SERVICE_UNAVAILABLE,
                    "What this session may read could not be checked; try again.",
                ))
            }
        }
    })
    .await;
    let actor = match checked {
        Ok(Ok(actor)) => actor,
        Ok(Err(failure)) => return failure.into_response(),
        Err(error) => return broken(error).into_response(),
    };
    let writes = !request.method().is_safe();
    request.extensions_mut().insert(Actor(actor.clone()));
    if writes {
        app.views.writing(&actor);
    }
    let response = next.run(request).await;
    if writes {
        app.views.wrote(&actor);
    }
    response
}

async fn command(
    State(app): State<Arc<App>>,
    Extension(actor): Extension<Actor>,
    headers: HeaderMap,
    Json(input): Json<ClientRequest>,
) -> ApiResult {
    blocking(move || {
        headers::acting(&app.root, &headers, &actor.0, input.acting.as_deref())?;
        let patrol = headers.get("ac-origin").is_some_and(|v| v == "patrol");
        let receipt = store::apply_from(
            &app.root,
            &Request {
                key: input.key,
                actor: actor.0,
                acting: input.acting,
                command: input.command,
            },
            "authenticated_workspace",
            patrol.then_some("patrol"),
        )?;
        app.mark(Mark::Refresh).map_err(|e| uncertain::ReceiptUncertain(
            format!("Request committed but hook marker refresh failed ({e}); retry the identical request.")))?;
        Ok(receipt)
    })
    .await
}

async fn hook_claim(
    State(app): State<Arc<App>>,
    Extension(actor): Extension<Actor>,
    Json(claim): Json<Value>,
) -> ApiResult {
    let session = claim["session"].as_str().unwrap_or_default().to_owned();
    blocking(move || super::delivery::hand(&app.root, &actor.0, &session, &CHECKS)).await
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
struct Find {
    text: String,
    #[serde(default)]
    links: store::Links,
}

async fn find(
    State(app): State<Arc<App>>,
    Extension(actor): Extension<Actor>,
    Query(Find { text, links }): Query<Find>,
) -> ApiResult {
    blocking(move || store::find(&app.root, &actor.0, &text, links)).await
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
        session_list::schema(&tx)?;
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
