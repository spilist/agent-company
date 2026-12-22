use super::{
    Actor, App, Arc, Extension, IntoResponse, Json, Query, Response, State, StatusCode, Value,
    blocking, blocking_value, first, json, reading, response_perf::BuildTime, share, store,
    terminal, views,
};
use crate::workspace::delivery;
use serde::Deserialize;

#[derive(Clone, Debug, Deserialize, Default)]
pub(super) struct Selection {
    session: Option<String>,
    seat: Option<bool>,
    workers: Option<bool>,
    wake: Option<bool>,
    rows: Option<String>,
    worker: Option<String>,
    work: Option<String>,
    omit: Option<String>,
    select: Option<bool>,
    pub task: Option<String>,
    status: Option<String>,
    read: Option<String>,
}

#[cfg(test)]
impl Selection {
    pub(super) fn of(session: Option<&str>) -> Self {
        Self {
            session: session.map(Into::into),
            ..Default::default()
        }
    }
}

#[derive(Clone, Debug, Default)]
pub(super) struct ScreenHeaders {
    pub(super) refresh: bool,
    pub(super) selected: Option<String>,
    after: Option<i64>,
    amended_after: Option<u64>,
    pub scope: Option<String>,
    pub brief: bool,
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
            brief: text("ac-wait") == Some("bounded"),
        }
    }

    #[cfg(test)]
    pub(super) fn of(refresh: bool, selected: Option<String>, scope: Option<String>) -> Self {
        Self {
            refresh,
            selected,
            scope,
            ..Default::default()
        }
    }

    pub(super) fn key(&self) -> String {
        format!(
            "{:?}{:?}{:?}{:?}",
            self.scope, self.selected, self.after, self.amended_after
        )
    }
}

/// How long the stats view keeps one answer: the waits are shown to the minute.
const STATS_REFRESH_SECONDS: u64 = 60;
pub(super) const VARY: &str =
    "AC-View, AC-Refresh, AC-Thread, AC-After, AC-After-Amendment, AC-Scope";

fn stats_refresh_seconds() -> u64 {
    std::env::var("AC_STATS_REFRESH_SECONDS")
        .ok()
        .and_then(|value| value.parse().ok())
        .filter(|&seconds| seconds > 0)
        .unwrap_or(STATS_REFRESH_SECONDS)
}

#[derive(Clone, Copy)]
pub(super) enum Under<'a> {
    Alone,
    Turn(#[allow(dead_code)] &'a views::Turn),
    Tasks(&'a store::TaskReads),
}

pub(super) fn build(
    app: &App,
    actor: &Actor,
    selection: &Selection,
    kind: &str,
    known: Option<&str>,
    screen: &ScreenHeaders,
    under: Under<'_>,
) -> crate::workspace::Result<(String, Option<Value>)> {
    if matches!(kind, "first" | "board") && !matches!(under, Under::Turn(_)) {
        return Err("a board is built only in its turn".into());
    }
    let board = kind != "full";
    let omit = selection.omit.clone();
    let ScreenHeaders {
        refresh: screen_refresh,
        selected,
        after,
        amended_after,
        scope,
        brief: _,
    } = screen.clone();
    if kind == "stats" {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?;
        let bucket = now.as_secs() / stats_refresh_seconds();
        let view = format!("{:?}{}{kind}{bucket}", app.started, actor.0);
        let tag = format!("\"{}\"", crate::storage::digest(view.as_bytes()));
        if known.is_some_and(|known| known.contains(&tag)) {
            return Ok((tag, None));
        }
        let stats = crate::workspace::stats::read(&app.root, Some(&actor.0))?;
        return Ok((tag, Some(json!({"stats": stats}))));
    }
    if known.is_some()
        && scope.is_none()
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
    let selected_view = store::Selection {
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
            scope: scope.as_deref(),
            selected: selected.as_deref(),
            after,
            amended_after,
        }),
    };
    let (tag, shown) = match under {
        Under::Tasks(tasks) => tasks.read(&app.root, selected_view, &view)?,
        _ => {
            let same = |tag: &str| known.is_some_and(|known| known == "*" || known.contains(tag));
            store::conditional_snapshot(&app.root, selected_view, &view, app.revision(), same)?
        }
    };
    let Some(mut shown) = shown else {
        return Ok((tag, None));
    };
    if kind == "board" {
        shown.selection.clear();
    }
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
        let labels = shown.screen_progress.as_mut().map(|row| row.labels.take());
        let mut value = store::screen_value(shown, selected.as_deref())?;
        if let Some(scope) = scope.as_deref() {
            #[cfg(test)]
            let labels = labels
                .filter(|_| !store::WHOLE.get())
                .or_else(|| Some(store::labels(&value)));
            store::scope_value(
                &mut value,
                scope,
                selected.as_deref(),
                labels.unwrap_or_default(),
            );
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
        return Ok((tag, Some(value)));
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
            "next": &shown.next,
            "uncovered": &shown.uncovered,
            "selection": &shown.selection,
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
            let mut officer = serde_json::to_value(&shown.main_brief.officer)?;
            crate::workspace::officer::narrow(&mut officer, &id);
            return Ok((
                tag,
                Some(json!({"status":{
                    "officer":officer,
                    "thread":thread,"frames":frames,"interpretations":interpretations,"board":board,"viewer":shown.actor
                }})),
            ));
        }
        return Ok((tag, Some(view)));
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
        return Ok((tag, Some(first::project(&view, &tasks, &comments)?)));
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
    Ok((tag, Some(view)))
}

pub(super) async fn snapshot(
    State(app): State<Arc<App>>,
    Extension(actor): Extension<Actor>,
    Query(selection): Query<Selection>,
    headers: axum::http::HeaderMap,
) -> std::result::Result<Response, (StatusCode, Json<Value>)> {
    if selection.select == Some(true) {
        return blocking(move || store::selection_view(&app.root, &actor.0))
            .await
            .map(IntoResponse::into_response);
    }
    let started = std::time::Instant::now();
    if let Some(omit) = &selection.omit {
        let whole = selection.seat != Some(true)
            && selection.workers != Some(true)
            && selection.wake != Some(true)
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
        let rows = match (selection.rows.as_deref(), selection.worker) {
            (Some("resume"), None) => store::WorkerRows::Resume,
            (Some("readings"), None) => store::WorkerRows::Readings,
            (None, Some(name)) => store::WorkerRows::Worker {
                name,
                work: selection.work.unwrap_or_default(),
            },
            _ => {
                return blocking(move || store::workers_view(&app.root, &actor.0))
                    .await
                    .map(IntoResponse::into_response);
            }
        };
        return share::workers(app, actor, rows, &headers).await;
    }
    if selection.wake == Some(true) {
        return share::wake(app, actor, &headers).await;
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
    if kind == "look"
        && let Some(id) = &selection.status
        && let Some(tool) = selection
            .read
            .as_deref()
            .filter(|s| matches!(*s, "summary" | "evidence" | "decisions"))
    {
        let (id, tool) = (id.clone(), tool.to_owned());
        return blocking(move || store::connected::read(&app.root, &actor.0, &id, &tool))
            .await
            .map(IntoResponse::into_response);
    }
    let known = headers.get("if-none-match").and_then(|v| v.to_str().ok());
    let screen = ScreenHeaders::read(&headers);
    let plain = selection.task.is_none()
        && selection.session.is_none()
        && selection.status.is_none()
        && selection.omit.is_none();
    if plain && matches!(kind, "first" | "board") {
        let patience = if screen.brief {
            views::Wait::Bounded
        } else {
            views::Wait::Held
        };
        let screen = if kind == "board" && screen.refresh {
            screen
        } else {
            Default::default()
        };
        let (ready, stale) = match views::read(&app, &actor, kind, known, screen, patience).await {
            Ok(read) => read,
            Err((status, body)) if views::building(status, &body) => {
                let later = [("retry-after", "1"), ("cache-control", "no-store")];
                let spent = BuildTime::since(started);
                return Ok((status, later, Extension(spent), Json(body)).into_response());
            }
            Err(failure) => return Err(views::refuse(failure)),
        };
        let answer = views::respond(ready, known, &headers).await;
        let mut response = answer.map_err(views::refuse)?;
        if stale {
            let one = axum::http::HeaderValue::from_static("1");
            response.headers_mut().insert("ac-stale", one);
        }
        response.extensions_mut().insert(BuildTime::since(started));
        return Ok(response);
    }
    let known = known.map(str::to_owned);
    if matches!(kind, "full" | "look") {
        return share::read(app, actor, selection, kind, known, screen, &headers).await;
    }
    let turn = match kind {
        "first" | "board" => Some(app.views.turn(kind).await),
        _ => None,
    };
    let (tag, view) = blocking_value(move || {
        let under = turn.as_ref().map_or(Under::Alone, Under::Turn);
        let known = known.as_deref();
        build(&app, &actor, &selection, kind, known, &screen, under)
    })
    .await?;
    let tag = [("etag", tag), ("vary", VARY.into())];
    Ok(match view {
        Some(view) => (tag, Json(view)).into_response(),
        None => (StatusCode::NOT_MODIFIED, tag).into_response(),
    })
}
