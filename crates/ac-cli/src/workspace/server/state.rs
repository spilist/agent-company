use super::{
    Actor, App, Arc, Extension, Failure, IntoResponse, Json, Query, Response, State, StatusCode,
    blocking, blocking_value, failed,
    headers::text,
    leads, refused,
    response_perf::BuildTime,
    share::Answer,
    store::{self, WakeReads},
    views::{self, Reader, Ready, Source, Wait, respond},
};
use serde::Deserialize;
use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

mod build;
use build::Loops;
pub(super) use build::{ScreenHeaders, Selection, Under, build};

const LOOP_AGE: Duration = Duration::from_secs(60);
const WARM_EVERY: Duration = Duration::from_secs(60);
const FOLLOW_EVERY: Duration = Duration::from_millis(200);
const QUIET: Duration = Duration::from_secs(3);

pub(super) async fn snapshot(
    State(app): State<Arc<App>>,
    Extension(actor): Extension<Actor>,
    Query(selection): Query<Selection>,
    headers: axum::http::HeaderMap,
) -> std::result::Result<Response, Failure> {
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
            return Err(refused(
                StatusCode::UNPROCESSABLE_ENTITY,
                "omit names top-level sections of the whole snapshot other than schema, actor and journal, and takes no other selection",
            ));
        }
    }
    if selection.seat == Some(true) {
        return blocking(move || store::seat_view(&app.root, &actor.0))
            .await
            .map(IntoResponse::into_response);
    }
    if selection.workers == Some(true) {
        return workers(app, actor, selection.loops, &headers).await;
    }
    if selection.wake == Some(true) {
        return wake(app, actor, &headers).await;
    }
    if text(&headers, "ac-view") == Some("stats") {
        return Err(refused(StatusCode::GONE, "reload the page"));
    }
    // The first read is the board's rows cut down to what a phone draws first.
    let kind = match (selection.task.is_some(), text(&headers, "ac-view")) {
        (true, _) => "full",
        (_, Some("look")) => "look",
        (_, Some("board")) => "board",
        (_, Some("first")) => "first",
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
    let known = text(&headers, "if-none-match");
    let screen = ScreenHeaders::read(&headers);
    let plain = selection.task.is_none()
        && selection.session.is_none()
        && selection.status.is_none()
        && selection.omit.is_none();
    if plain && matches!(kind, "first" | "board") {
        let patience = if screen.brief {
            Wait::Bounded
        } else {
            Wait::Held
        };
        let refresh = kind == "board" && screen.refresh;
        let screen = if refresh { screen } else { Default::default() };
        let (ready, stale) = match board(&app, &actor, kind, known, screen, patience).await {
            Err(failure) if views::building(&failure) => {
                let later = [("retry-after", "1"), ("cache-control", "no-store")];
                let spent = BuildTime::since(started);
                let (status, body) = failure;
                return Ok((status, later, Extension(spent), body).into_response());
            }
            read => read?,
        };
        let answer = app.views.sent().answer(&actor.0, ready, known, &headers);
        let mut response = answer.await?;
        if stale {
            let one = axum::http::HeaderValue::from_static("1");
            response.headers_mut().insert("ac-stale", one);
        }
        response.extensions_mut().insert(BuildTime::since(started));
        return Ok(response);
    }
    let known = known.map(str::to_owned);
    if matches!(kind, "full" | "look") {
        return whole(app, actor, selection, kind, known, screen, &headers).await;
    }
    let turn = app.views.turn(kind).await;
    let (tag, view) = blocking_value(move || {
        let (known, under) = (known.as_deref(), Under::Turn(&turn));
        build(&app, &actor, &selection, kind, known, &screen, under)
    })
    .await?;
    Ok(match view {
        Some(view) => ([("etag", tag), ("vary", views::VARY.into())], Json(view)).into_response(),
        None => views::unchanged(tag),
    })
}

async fn workers(
    app: Arc<App>,
    actor: Actor,
    loops: Loops,
    headers: &axum::http::HeaderMap,
) -> Result<Response, Failure> {
    let Some(rows) = loops.asked() else {
        return blocking(move || store::workers_view(&app.root, &actor.0))
            .await
            .map(IntoResponse::into_response);
    };
    let source = app.clone();
    let answer = blocking_value(move || {
        let key = format!("{:?} {rows:?}", actor.0);
        let (revision, now) = (source.revision(), Instant::now());
        let held = |all: &mut HashMap<String, (i64, Instant, Answer)>| {
            all.retain(|_, (_, made, _)| now.duration_since(*made) < LOOP_AGE);
            let kept = all.get(&key).filter(|kept| Some(kept.0) == revision);
            kept.map(|kept| kept.2.clone())
        };
        let loops = || source.share.loops.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(kept) = held(&mut loops()) {
            return Ok(kept);
        }
        let view = store::worker_rows(&source.root, &actor.0, &rows)?;
        let answer = Arc::new(Ready::whole(&view)?);
        if let Some(revision) = revision {
            loops().insert(key, (revision, now, answer.clone()));
        }
        Ok(answer)
    })
    .await?;
    respond(answer, None, headers).await
}

async fn wake(
    app: Arc<App>,
    actor: Actor,
    headers: &axum::http::HeaderMap,
) -> Result<Response, Failure> {
    let key = format!("wake {:?}", actor.0);
    let (opened, source) = (app.clone(), app.clone());
    let open = move || WakeReads::open(&opened.root).map_err(failed);
    let build = move |reads: &WakeReads| {
        let view = reads.view(&source.root, &actor.0);
        view.and_then(|view| Ready::whole(&view))
            .map(Arc::new)
            .map_err(failed)
    };
    let asked = (key.as_str(), false, Instant::now());
    let answer = app.share.read_over(&app.share.wakes, asked, open, build);
    respond(answer.await?, None, headers).await
}

async fn whole(
    app: Arc<App>,
    actor: Actor,
    selection: Selection,
    kind: &'static str,
    known: Option<String>,
    screen: ScreenHeaders,
    headers: &axum::http::HeaderMap,
) -> Result<Response, Failure> {
    let arrived = Instant::now();
    let key = format!("{kind} {:?} {selection:?} {screen:?}", actor.0);
    let asked = (
        app.clone(),
        actor.clone(),
        selection.clone(),
        screen.clone(),
    );
    let (lead, same) = blocking_value(move || {
        let (app, actor, selection, screen) = asked;
        let db = crate::storage::read_database(&app.root.join("journal.sqlite3"))?;
        let lead = leads(&db, &actor.0)?;
        if known.is_none() {
            return Ok((lead, None));
        }
        let (tag, _) = build(
            &app,
            &actor,
            &selection,
            kind,
            Some("*"),
            &screen,
            Under::Alone,
        )?;
        Ok((lead, views::holds(known.as_deref(), &tag).then_some(tag)))
    })
    .await?;
    if let Some(tag) = same {
        return Ok(views::unchanged(tag));
    }
    let source = app.clone();
    let make = move || {
        build(
            &source,
            &actor,
            &selection,
            kind,
            None,
            &screen,
            Under::Alone,
        )
        .and_then(|(tag, view)| Ready::new(tag, &view.ok_or("Missing view")?))
        .map(Arc::new)
        .map_err(failed)
    };
    let answer = app.share.read(&key, lead, arrived, make).await?;
    respond(answer, None, headers).await
}

async fn board(
    app: &Arc<App>,
    actor: &Actor,
    kind: &'static str,
    known: Option<&str>,
    screen: ScreenHeaders,
    patience: Wait,
) -> Result<(Arc<Ready>, bool), Failure> {
    let revision = app.clone();
    let (builder, viewer) = (app.clone(), actor.clone());
    let (refresh, ahead) = (screen.refresh, screen.scope.is_none());
    let key = match refresh {
        true => format!("{kind} {}{}", actor.0, screen.key()),
        false => format!("{kind} {}", actor.0),
    };
    let name = key.clone();
    let source = Arc::new(Source {
        revision: Box::new(move || revision.revision()),
        build: Box::new(move |turn, known| {
            let written = builder.views.written(&viewer.0);
            build(
                &builder,
                &viewer,
                &Selection::default(),
                kind,
                known,
                &screen,
                Under::Turn(turn),
            )
            .and_then(|(stamp, view)| {
                let reader = format!("{:?}{name}/{written}/", builder.started);
                view.map(|view| Ready::by_content(stamp, &reader, view))
                    .transpose()
            })
            .map_err(failed)
        }),
    });
    let first = format!("first {}", actor.0);
    let reader = Reader {
        actor: &actor.0,
        known,
        after: (kind == "board").then_some(&first),
        patience,
        ahead,
    };
    app.views.read(&key, reader, source).await
}

pub(super) async fn follow(app: Arc<App>) {
    let (mut last, mut changed) = (None, None::<Instant>);
    loop {
        let probe = app.clone();
        let seen = tokio::task::spawn_blocking(move || probe.revision())
            .await
            .ok()
            .flatten();
        if seen != last {
            if changed.is_none_or(|at| at.elapsed() >= QUIET) {
                app.views.follow(seen);
            }
            changed = Some(Instant::now());
        }
        last = seen;
        tokio::time::sleep(FOLLOW_EVERY).await;
    }
}

pub(super) async fn keep_open(app: Arc<App>) {
    let commander = Actor("commander".into());
    loop {
        let began = Instant::now();
        for (kind, refresh) in [("first", false), ("board", true)] {
            let screen = ScreenHeaders {
                refresh,
                ..Default::default()
            };
            let _ = board(&app, &commander, kind, None, screen, Wait::Fresh).await;
        }
        let rest = WARM_EVERY.max(10 * began.elapsed());
        let _ = tokio::time::timeout(rest, app.views.woken()).await;
    }
}

#[derive(Deserialize)]
pub(super) struct Observed {
    task: String,
    retirement: Option<bool>,
    release: Option<bool>,
}

pub(super) async fn worker_facts(
    State(app): State<Arc<App>>,
    Extension(Actor(actor)): Extension<Actor>,
    Query(asked): Query<Observed>,
) -> super::ApiResult {
    let said = |flag| flag == Some(true);
    let flags = (said(asked.retirement), said(asked.release));
    blocking(move || {
        crate::workspace::worker::machines::worker_facts(&app.root, &actor, &asked.task, flags)
    })
    .await
}

#[cfg(test)]
#[test]
fn a_loop_reads_the_store_again_only_after_a_change() {
    let dir = tempfile::tempdir().unwrap();
    store::initialize(dir.path()).unwrap();
    let app = Arc::new(super::compare_tests::app(dir.path()));
    let readings = Loops {
        rows: Some("readings".into()),
        ..Default::default()
    };
    let read = || {
        let headers = axum::http::HeaderMap::new();
        let actor = Actor("commander".into());
        let answer = workers(app.clone(), actor, readings.clone(), &headers);
        tokio::runtime::Runtime::new()
            .unwrap()
            .block_on(answer)
            .unwrap();
        let loops = app.share.loops.lock().unwrap();
        assert_eq!(loops.len(), 1);
        loops.values().next().unwrap().2.clone()
    };
    let first = read();
    assert!(Arc::ptr_eq(&first, &read()), "nothing changed");
    let db = crate::storage::database(&dir.path().join("journal.sqlite3")).unwrap();
    db.pragma_update(None, "foreign_keys", false).unwrap();
    db.execute(
        "INSERT INTO workspace_readings(source,subject,level,summary,since,observed_at,valid_seconds)
         VALUES('main','Worker w exit blocked','attention','Look','2026-01-01T00:00:00Z','2026-01-01T00:00:00Z',60)",
        [],
    )
    .unwrap();
    let told = |answer: &Ready| {
        let packed = flate2::read::GzDecoder::new(&answer.gzip[..]);
        std::io::read_to_string(packed).unwrap()
    };
    let second = read();
    assert!(told(&second).contains("Worker w exit blocked"));
    assert!(!told(&first).contains("Worker w exit blocked"));
    assert!(Arc::ptr_eq(&second, &read()));
}
