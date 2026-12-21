use super::views;
use super::{
    Actor, App, Arc, Extension, IntoResponse, Json, Query, Response, State, StatusCode, Value,
    blocking, blocking_value, budget, first, json, reading, store, terminal,
};
use crate::workspace::delivery;
use serde::Deserialize;

#[derive(Deserialize, Clone)]
pub(super) struct Selection {
    session: Option<String>,
    seat: Option<bool>,
    workers: Option<bool>,
    omit: Option<String>,
    task: Option<String>,
    status: Option<String>,
}

#[derive(Clone, Default)]
pub(super) struct ScreenHeaders {
    refresh: bool,
    selected: Option<String>,
    after: Option<i64>,
    amended_after: Option<u64>,
    pub scope: Option<String>,
    pub bounded: bool,
}

impl ScreenHeaders {
    fn read(headers: &axum::http::HeaderMap) -> Self {
        let text = |name: &str| headers.get(name).and_then(|value| value.to_str().ok());
        Self {
            refresh: text("ac-refresh") == Some("1"),
            selected: text("ac-thread").map(str::to_owned),
            after: text("ac-after").and_then(|value| value.parse().ok()),
            amended_after: text("ac-after-amendment").and_then(|value| value.parse().ok()),
            scope: text("ac-scope")
                .filter(|scope| !scope.is_empty() && scope.len() <= 512)
                .map(str::to_owned),
            bounded: text("ac-wait") == Some("bounded"),
        }
    }

    pub(super) fn key(&self) -> String {
        format!(
            "{:?}{:?}{:?}{:?}",
            self.scope, self.selected, self.after, self.amended_after
        )
    }
}

pub(super) enum Prepared {
    Json { tag: String, value: Value },
    Bytes { tag: String, body: Vec<u8> },
    NotModified { tag: String },
}

/// How long the stats view keeps one answer: the waits are shown to the minute.
const STATS_REFRESH_SECONDS: u64 = 60;
const VARY: &str = "AC-View, AC-Refresh, AC-Thread, AC-After, AC-After-Amendment, AC-Scope";

fn stats_refresh_seconds() -> u64 {
    std::env::var("AC_STATS_REFRESH_SECONDS")
        .ok()
        .and_then(|value| value.parse().ok())
        .filter(|&seconds| seconds > 0)
        .unwrap_or(STATS_REFRESH_SECONDS)
}

pub(super) fn build(
    app: &Arc<App>,
    actor: &Actor,
    selection: &Selection,
    kind: &str,
    known: Option<&axum::http::HeaderValue>,
    screen: &ScreenHeaders,
) -> crate::workspace::Result<Prepared> {
    let board = kind != "full";
    let omit = selection.omit.clone();
    let whole =
        kind == "full" && selection.task.is_none() && selection.session.is_none() && omit.is_none();
    let ScreenHeaders {
        refresh: screen_refresh,
        selected,
        after,
        amended_after,
        scope,
        bounded: _,
    } = screen.clone();
    // The board's statistics follow the clock: this view's tag changes once per refresh
    // interval and with nothing else, so an unchanged interval answers 304 without reading
    // the store, and a store change still reaches the page through the board's own tag.
    if kind == "stats" {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?;
        let bucket = now.as_secs() / stats_refresh_seconds();
        let view = format!("{:?}{}{kind}{bucket}", app.started, actor.0);
        let tag = format!("\"{}\"", crate::storage::digest(view.as_bytes()));
        if known.is_some_and(|known| known.to_str().is_ok_and(|known| known.contains(&tag))) {
            return Ok(Prepared::NotModified { tag });
        }
        let stats = crate::workspace::stats::read(&app.root, Some(&actor.0))?;
        return Ok(Prepared::Json {
            tag,
            value: json!({"stats": stats}),
        });
    }
    if known.is_some()
        && matches!(kind, "full" | "board")
        && actor.0 == "commander"
        && selection.task.is_none()
        && selection.session.is_none()
    {
        store::terminal::catch_up(&app.root);
    }
    if let Some((base, _)) = &app.overlord
        && app.host.get().is_none()
        && let Ok(host) = delivery::host(base)
    {
        let _ = app.host.set(host);
    }
    let overlord = app.overlord.as_ref().zip(app.host.get());
    let panes = overlord.map_or_else(Vec::new, |_| app.watch.panes());
    let session = if selection.task.is_some() {
        Some(actor.0.as_str())
    } else {
        selection.session.as_deref()
    };
    let chosen = delivery::chosen(&app.root, &panes)?;
    let view = format!(
        "{:?}{}{session:?}{overlord:?}{chosen:?}{kind}{:?}{omit:?}{}{:?}{after:?}{amended_after:?}{scope:?}",
        app.started,
        actor.0,
        (&selection.task, &selection.status),
        if screen_refresh { "screen" } else { "" },
        selected
    );
    let use_screen = screen_refresh
        && kind == "board"
        && selection.task.is_none()
        && selection.session.is_none()
        && omit.is_none();
    let (tag, shown) = store::conditional_snapshot(
        &app.root,
        store::Selection {
            session,
            viewer: Some(&actor.0),
            task: selection.task.as_deref(),
            detail: kind == "full" && selection.task.is_none(),
            kind: match kind {
                "first" => store::SnapshotKind::First,
                "look" => store::SnapshotKind::Look,
                _ => store::SnapshotKind::Full,
            },
            screen: use_screen.then_some(store::Screen {
                selected: selected.as_deref(),
                after,
                amended_after,
            }),
        },
        &view,
        app.revision(),
        |tag| known.is_some_and(|known| known.to_str().is_ok_and(|known| known.contains(tag))),
    )?;
    let Some(mut shown) = shown else {
        return Ok(Prepared::NotModified { tag });
    };
    if board {
        for pending in &mut shown.delivery.pending {
            pending.messages.clear();
        }
        for waiting in &mut shown.main_brief.waiting_delivery {
            if let Some(row) = waiting.as_object_mut() {
                row.remove("messages");
            }
        }
    }
    if use_screen {
        let mut value = store::screen_value(shown, selected.as_deref())?;
        if let Some(scope) = scope.as_deref() {
            store::scope_value(&mut value, scope, selected.as_deref());
        }
        if let Some(((_, page), host)) = overlord {
            value["files"] = json!(format!("{page}/f/{host}"));
            value["overlord"] = json!(page);
            let mut panes = serde_json::Map::new();
            for thread in value["threads"].as_array().into_iter().flatten() {
                if let Some(id) = thread["id"].as_str()
                    && let Some(pane) = chosen.get(id)
                {
                    panes.insert(id.to_owned(), json!({"host":host,"pane":pane}));
                }
            }
            value["panes"] = Value::Object(panes);
        }
        let ids: Vec<String> = value["threads"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|thread| thread["id"].as_str().map(str::to_owned))
            .collect();
        value["read_publications"] = json!(reading::list(&app.root, &actor.0)?);
        value["terminal_openings"] = terminal::all_for(&app.root, &ids)?;
        return Ok(Prepared::Json { tag, value });
    }
    let first = kind == "first";
    if kind == "look" {
        let mut home = serde_json::to_value(&shown.home)?;
        for promise in home["promises"].as_array_mut().into_iter().flatten() {
            if let Some(row) = promise.as_object_mut() {
                row.remove("body");
            }
        }
        let mut view = json!({
            "schema": shown.schema,
            "actor": &shown.actor,
            "questions": &shown.questions,
            "decisions": &shown.decisions,
            "waiting": &shown.waiting,
            "home": home,
            "goals": &shown.goals,
            "threads": &shown.threads,
            "journal": {"tasks": &shown.journal.tasks},
            "sessions": &shown.sessions,
            "conditions": &shown.conditions,
            "idle_offer": &shown.idle_offer,
            "seat": &shown.seat,
            "main_brief": {
                "main_session": &shown.main_brief.main_session,
                "possible_answers": &shown.main_brief.possible_answers,
            },
            "owed_replies": shown.history.as_ref().map_or(&[][..], |history| &history.owed_replies),
            "push_devices": shown.push_devices,
            "push_decisions": shown.push_decisions,
            "push_delivery": &shown.push_delivery,
            "perf": &shown.perf,
            "installed": &shown.installed,
        });
        if let Some((_, host)) = overlord {
            view["panes"] = json!({});
            for thread in &shown.threads {
                if let Some(pane) = chosen.get(&thread.thread.id) {
                    view["panes"][&thread.thread.id] = json!({"host":host,"pane":pane});
                }
            }
        }
        view["terminal_openings"] = json!(terminal::all(&app.root, &shown.threads)?);
        if let Some(id) = selection.status.clone() {
            let thread = shown.threads.iter().find(|row| row.thread.id == id);
            let frames: Vec<_> = shown.frames.iter().filter(|row| row.thread == id).collect();
            let interpretations: Vec<_> = shown
                .interpretations
                .iter()
                .filter(|row| row["thread"] == id)
                .collect();
            let board =
                crate::workspace::board_text::board_lines(&view, "ENDPOINT", "SESSION_CREDENTIAL");
            return Ok(Prepared::Json {
                tag,
                value: json!({"status":{
                    "thread":thread,"frames":frames,"interpretations":interpretations,"board":board,"viewer":shown.actor
                }}),
            });
        }
        return Ok(Prepared::Json { tag, value: view });
    }
    // Select titles and opening messages from the typed rows without allocating
    // JSON for every task report, revision body and comment in the workspace.
    let rows = first.then(|| {
        (
            std::mem::take(&mut shown.journal.tasks),
            std::mem::take(&mut shown.comments),
        )
    });
    // Avoid materializing the audit trail and cited transcripts as JSON for the board.
    let missions = board.then(|| {
        shown.journal.entries.clear();
        std::mem::take(&mut shown.journal.missions)
    });
    let mut view = serde_json::to_value(&shown)?;
    if kind == "board" {
        view["amendment_cursors"] = store::amendment_cursors(&shown.comments, None, 0);
        view["comment_cursors"] = store::comment_cursors(&shown.comments, None);
    }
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
    if let Some((tasks, comments)) = rows {
        return Ok(Prepared::Json {
            tag,
            value: first::project(&view, &tasks, &comments)?,
        });
    }
    view["read_publications"] = json!(reading::list(&app.root, &actor.0)?);
    view["terminal_openings"] = terminal::all(&app.root, &shown.threads)?;
    if let Some(omit) = &omit {
        let object = view.as_object_mut().ok_or("Missing snapshot")?;
        for name in omit.split(',') {
            if object.remove(name).is_some() {
                object
                    .entry("omitted")
                    .or_insert_with(|| json!([]))
                    .as_array_mut()
                    .ok_or("Missing omitted list")?
                    .push(json!(name));
            }
        }
    }
    if whole {
        let body = serde_json::to_vec(&view)?;
        budget::record(&app.root, &view, body.len() as u64);
        Ok(Prepared::Bytes { tag, body })
    } else {
        Ok(Prepared::Json { tag, value: view })
    }
}

pub(super) async fn snapshot(
    State(app): State<Arc<App>>,
    Extension(actor): Extension<Actor>,
    Query(selection): Query<Selection>,
    headers: axum::http::HeaderMap,
) -> std::result::Result<Response, (StatusCode, Json<Value>)> {
    if let Some(omit) = &selection.omit {
        let whole = selection.seat != Some(true)
            && selection.workers != Some(true)
            && selection.task.is_none()
            && !headers.contains_key("ac-view");
        let named = |name: &str| {
            (1..=40).contains(&name.len())
                && name.bytes().all(|b| b.is_ascii_lowercase() || b == b'_')
                && !matches!(name, "schema" | "actor" | "journal" | "omitted")
        };
        if !whole || !omit.split(',').all(named) {
            return Err((
                StatusCode::UNPROCESSABLE_ENTITY,
                Json(
                    json!({"error":"omit names top-level sections of the whole snapshot other than schema, actor and journal, and takes no other selection"}),
                ),
            ));
        }
    }
    if selection.seat == Some(true) {
        return blocking(move || store::seat_view(&app.root, &actor.0))
            .await
            .map(IntoResponse::into_response);
    }
    if selection.workers == Some(true) {
        return blocking(move || store::workers_view(&app.root, &actor.0))
            .await
            .map(IntoResponse::into_response);
    }
    // The first read is the board's rows cut down to what a phone draws first.
    let kind = match (
        selection.task.is_some(),
        headers.get("ac-view").and_then(|v| v.to_str().ok()),
    ) {
        (true, _) => "full",
        (_, Some("look")) => "look",
        (_, Some("board")) => "board",
        (_, Some("first")) => "first",
        (_, Some("stats")) => "stats",
        _ => "full",
    };
    let known = headers.get("if-none-match").cloned();
    let screen = ScreenHeaders::read(&headers);
    let cacheable = matches!(kind, "first" | "look")
        && selection.task.is_none()
        && selection.session.is_none()
        && selection.status.is_none()
        && selection.omit.is_none();
    let scoped = kind == "board"
        && screen.refresh
        && screen.scope.is_some()
        && selection.task.is_none()
        && selection.session.is_none()
        && selection.status.is_none()
        && selection.omit.is_none();
    if cacheable || scoped {
        let bounded = screen.bounded && kind != "look";
        let screen = scoped.then_some(screen);
        return match views::read(&app, &actor, &selection, kind, screen, bounded).await {
            Ok((ready, stale)) => {
                let mut response = cached(&ready, known.as_ref(), &headers);
                if stale {
                    response
                        .headers_mut()
                        .insert("ac-stale", axum::http::HeaderValue::from_static("1"));
                }
                Ok(response)
            }
            Err((status, body)) if views::building(status, &body) => Ok((
                status,
                [("retry-after", "1"), ("cache-control", "no-store")],
                body,
            )
                .into_response()),
            Err(failure) => Err(failure),
        };
    }
    let prepared =
        blocking_value(move || build(&app, &actor, &selection, kind, known.as_ref(), &screen))
            .await?;
    Ok(match prepared {
        Prepared::Json { tag, value } => {
            ([("etag", tag), ("vary", VARY.into())], Json(value)).into_response()
        }
        Prepared::Bytes { tag, body } => (
            [
                ("content-type", "application/json".into()),
                ("etag", tag),
                ("vary", VARY.into()),
            ],
            body,
        )
            .into_response(),
        Prepared::NotModified { tag } => (
            StatusCode::NOT_MODIFIED,
            [("etag", tag), ("vary", VARY.into())],
        )
            .into_response(),
    })
}

fn cached(
    ready: &views::Ready,
    known: Option<&axum::http::HeaderValue>,
    headers: &axum::http::HeaderMap,
) -> Response {
    let vary = format!("{VARY}, Accept-Encoding");
    if known.is_some_and(|known| known.to_str().is_ok_and(|known| known.contains(&ready.tag))) {
        return (
            StatusCode::NOT_MODIFIED,
            [("etag", ready.tag.clone()), ("vary", vary)],
        )
            .into_response();
    }
    let gzip = headers
        .get_all("accept-encoding")
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(','))
        .any(|coding| {
            let mut parts = coding.split(';');
            parts
                .next()
                .is_some_and(|name| name.trim().eq_ignore_ascii_case("gzip"))
                && parts.all(|param| {
                    param
                        .trim()
                        .strip_prefix("q=")
                        .and_then(|q| q.trim().parse::<f32>().ok())
                        .is_none_or(|q| q > 0.0)
                })
        });
    let body = if gzip {
        ready.gzip.clone()
    } else {
        match ready.raw() {
            Ok(raw) => raw.into(),
            Err(e) => {
                return (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(json!({"error": e.to_string()})),
                )
                    .into_response();
            }
        }
    };
    let mut response = (
        [
            ("content-type", "application/json".to_owned()),
            ("etag", ready.tag.clone()),
            ("vary", vary),
        ],
        body,
    )
        .into_response();
    if gzip {
        response.headers_mut().insert(
            axum::http::header::CONTENT_ENCODING,
            axum::http::HeaderValue::from_static("gzip"),
        );
    }
    response
}
