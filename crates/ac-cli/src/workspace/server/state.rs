use super::{
    Actor, App, Arc, Extension, IntoResponse, Json, Query, Response, State, StatusCode, Value,
    blocking, failure, first, json, reading, share, store, terminal,
};
use crate::workspace::delivery;
use serde::Deserialize;

#[derive(Clone, Debug, Deserialize)]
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
    let known = headers.get("if-none-match").cloned();
    let arrived = std::time::Instant::now();
    let held = move |tag: &str| {
        known
            .as_ref()
            .is_some_and(|known| known.to_str().is_ok_and(|known| known.contains(tag)))
    };
    // The board's statistics follow the clock: this view's tag changes once per refresh
    // interval and with nothing else, so an unchanged interval answers 304 without reading
    // the store, and a store change still reaches the page through the board's own tag.
    if kind == "stats" {
        let Json(mut answer) = blocking(move || {
            let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?;
            let bucket = now.as_secs() / stats_refresh_seconds();
            let view = format!("{:?}{}{kind}{bucket}", app.started, actor.0);
            let tag = format!("\"{}\"", crate::storage::digest(view.as_bytes()));
            if held(&tag) {
                return Ok(json!({"tag": tag}));
            }
            let stats = crate::workspace::stats::read(&app.root, Some(&actor.0))?;
            Ok(json!({"tag": tag, "view": {"stats": stats}}))
        })
        .await?;
        let etag = answer["tag"].as_str().unwrap_or_default().to_owned();
        let tag = [("etag", etag), ("vary", "AC-View".into())];
        return Ok(match answer.get_mut("view") {
            Some(view) => (tag, Json(view.take())).into_response(),
            None => (StatusCode::NOT_MODIFIED, tag).into_response(),
        });
    }
    // The tag alone costs milliseconds, so an unchanged poll never waits for a turn to build.
    let (asking, reader, wanted) = (app.clone(), actor.clone(), selection.clone());
    let polled = headers.contains_key("if-none-match");
    let Json(now) = blocking(move || {
        if polled
            && matches!(kind, "full" | "board")
            && reader.0 == "commander"
            && wanted.task.is_none()
            && wanted.session.is_none()
        {
            store::terminal::catch_up(&asking.root);
        }
        let (tag, _) = build(&asking, &reader, &wanted, kind, Source::Tag)?;
        Ok(json!({"lead": share::lead(&asking, &reader.0)?, "unchanged": held(&tag), "tag": tag}))
    })
    .await?;
    let tag = now["tag"].as_str().unwrap_or_default();
    if now["unchanged"] == true {
        let tag = [("etag", tag.to_owned()), ("vary", "AC-View".into())];
        return Ok((StatusCode::NOT_MODIFIED, tag).into_response());
    }
    let key = format!("{kind} {:?} {selection:?}", actor.0);
    let lead = now["lead"] == true;
    let whole = kind == "full" && selection.task.is_none();
    let narrowed = selection.task.is_some();
    let source = app.clone();
    let answer = move |from: Source<'_>| {
        build(&source, &actor, &selection, kind, from)
            .and_then(|(tag, view)| share::encode(tag, &view.ok_or("Missing view")?, whole))
            .map_err(|e| failure(e.as_ref()))
    };
    let answered = async {
        let answer = if narrowed {
            let opened = app.clone();
            let open = move || {
                store::TaskReads::open(&opened.root, opened.revision())
                    .map_err(|e| failure(e.as_ref()))
            };
            app.share
                .read_task(&key, lead, arrived, open, move |tasks| {
                    answer(Source::Tasks(tasks))
                })
                .await
        } else {
            let build = move || answer(Source::Store);
            app.share.read(&key, lead, arrived, build).await
        };
        share::respond(&app.share, lead, answer?, &headers).await
    };
    answered
        .await
        .map_err(|(status, body)| (status, Json(body)))
}

enum Source<'a> {
    Tag,
    Store,
    Tasks(&'a store::TaskReads),
}

/// One view and its tag, or the tag alone.
fn build(
    app: &App,
    actor: &Actor,
    selection: &Selection,
    kind: &str,
    from: Source<'_>,
) -> crate::workspace::Result<(String, Option<Value>)> {
    let board = kind != "full";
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
    let selected = store::Selection {
        session,
        viewer: Some(&actor.0),
        task: selection.task.as_deref(),
        detail: kind == "full" && selection.task.is_none(),
        kind: match kind {
            "first" => store::SnapshotKind::First,
            "look" => store::SnapshotKind::Look,
            _ => store::SnapshotKind::Full,
        },
    };
    let (tag, shown) = match from {
        Source::Tasks(tasks) => tasks.read(&app.root, selected, &view)?,
        from => {
            let only_tag = matches!(from, Source::Tag);
            let revision = app.revision();
            store::conditional_snapshot(&app.root, selected, &view, revision, |_| only_tag)?
        }
    };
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
