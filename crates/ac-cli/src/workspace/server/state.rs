use super::{
    Actor, App, Arc, Extension, IntoResponse, Json, Query, Response, State, StatusCode, Value,
    blocking, blocking_value, first, json, reading, store, terminal, views,
};
use crate::workspace::delivery;
use serde::Deserialize;

#[derive(Deserialize, Default)]
pub(super) struct Selection {
    session: Option<String>,
    seat: Option<bool>,
    task: Option<String>,
    status: Option<String>,
}

/// How long the stats view keeps one answer: the waits are shown to the minute.
const STATS_REFRESH_SECONDS: u64 = 60;

fn stats_refresh_seconds() -> u64 {
    std::env::var("AC_STATS_REFRESH_SECONDS")
        .ok()
        .and_then(|value| value.parse().ok())
        .filter(|&seconds| seconds > 0)
        .unwrap_or(STATS_REFRESH_SECONDS)
}

/// One view of the store and its tag, or the tag alone when `known` already names it.
pub(super) fn build(
    app: &App,
    actor: &Actor,
    selection: &Selection,
    kind: &str,
    known: Option<&str>,
) -> crate::workspace::Result<(String, Option<Value>)> {
    let board = kind != "full";
    // The board's statistics follow the clock: this view's tag changes once per refresh
    // interval and with nothing else, so an unchanged interval answers 304 without reading
    // the store, and a store change still reaches the page through the board's own tag.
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
        "{:?}{}{session:?}{overlord:?}{chosen:?}{kind}{:?}",
        app.started,
        actor.0,
        (&selection.task, &selection.status)
    );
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
        },
        &view,
        app.revision(),
        |tag| known.is_some_and(|known| known.contains(tag)),
    )?;
    let Some(mut shown) = shown else {
        return Ok((tag, None));
    };
    let first = kind == "first";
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
        if let Some(id) = &selection.status {
            let thread = shown.threads.iter().find(|row| row.thread.id == *id);
            let frames: Vec<_> = shown
                .frames
                .iter()
                .filter(|row| row.thread == *id)
                .collect();
            let interpretations: Vec<_> = shown
                .interpretations
                .iter()
                .filter(|row| row["thread"] == *id)
                .collect();
            let board =
                crate::workspace::board_text::board_lines(&view, "ENDPOINT", "SESSION_CREDENTIAL");
            return Ok((
                tag,
                Some(json!({"status":{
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
    Ok((tag, Some(view)))
}

pub(super) async fn snapshot(
    State(app): State<Arc<App>>,
    Extension(actor): Extension<Actor>,
    Query(selection): Query<Selection>,
    headers: axum::http::HeaderMap,
) -> std::result::Result<Response, (StatusCode, Json<Value>)> {
    if selection.seat == Some(true) {
        return blocking(move || store::seat_view(&app.root, &actor.0))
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
    let known = headers.get("if-none-match").and_then(|v| v.to_str().ok());
    let kept =
        selection.task.is_none() && selection.session.is_none() && selection.status.is_none();
    if kept && matches!(kind, "first" | "board" | "look") {
        let patience = match kind {
            "look" => views::Wait::Fresh,
            _ => views::Wait::Held,
        };
        let read = views::read(&app, &actor, kind, known, patience).await;
        let (ready, stale) = read.map_err(views::refuse)?;
        let answer = views::respond(ready, known, &headers).await;
        let mut response = answer.map_err(views::refuse)?;
        if stale {
            let one = axum::http::HeaderValue::from_static("1");
            response.headers_mut().insert("ac-stale", one);
        }
        return Ok(response);
    }
    let known = known.map(str::to_owned);
    let (tag, view) =
        blocking_value(move || build(&app, &actor, &selection, kind, known.as_deref())).await?;
    let tag = [("etag", tag), ("vary", "AC-View".into())];
    Ok(match view {
        Some(view) => (tag, Json(view)).into_response(),
        None => (StatusCode::NOT_MODIFIED, tag).into_response(),
    })
}
