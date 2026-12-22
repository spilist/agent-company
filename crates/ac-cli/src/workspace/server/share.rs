use super::state::{ScreenHeaders, Selection, Under, VARY, build};
use super::views::{self, Failure, Ready, Views, broken, refuse, respond};
use super::{
    Actor, App, Arc, IntoResponse, Json, Response, StatusCode, Value, blocking, blocking_value,
    failure,
};
use crate::workspace::{
    lifecycle,
    store::{self, TaskReads, WakeReads, WorkerRows},
};
use std::{
    collections::HashMap,
    sync::{Mutex, Weak},
    time::{Duration, Instant},
};
use tokio::sync::{OwnedSemaphorePermit, Semaphore};

type Answer = Arc<Ready>;

struct Built<T> {
    started: Instant,
    made: Result<T, Failure>,
}

type Turn<T> = tokio::sync::Mutex<Option<Built<T>>>;
type Shared<R> = (Instant, Arc<tokio::sync::Mutex<R>>);

struct Turns<T>(Mutex<HashMap<String, Weak<Turn<T>>>>);

impl<T: Clone + Send + 'static> Turns<T> {
    fn turn(&self, key: &str) -> Arc<Turn<T>> {
        let mut all = self.0.lock().unwrap_or_else(|e| e.into_inner());
        all.retain(|_, turn| turn.strong_count() > 0);
        if let Some(turn) = all.get(key).and_then(Weak::upgrade) {
            return turn;
        }
        let turn = Arc::new(Turn::new(None));
        all.insert(key.to_owned(), Arc::downgrade(&turn));
        turn
    }

    async fn read<B: Send + 'static>(
        &self,
        key: &str,
        arrived: Instant,
        ready: impl Future<Output = Result<(Permit, Instant, B), Failure>>,
        build: impl FnOnce(B) -> Result<T, Failure> + Send + 'static,
    ) -> Result<T, Failure> {
        let mut turn = self.turn(key).lock_owned().await;
        if let Some(built) = turn.as_ref().filter(|built| built.started >= arrived) {
            return built.made.clone();
        }
        let (permit, started, base) = ready.await?;
        tokio::task::spawn_blocking(move || {
            let _permit = permit;
            let made = build(base);
            *turn = Some(Built {
                started,
                made: made.clone(),
            });
            made
        })
        .await
        .map_err(broken)?
    }
}

struct Permit {
    _member: Option<OwnedSemaphorePermit>,
    _turn: views::Turn,
}

pub(super) struct Share {
    members: Arc<Semaphore>,
    views: Views,
    answers: Turns<Answer>,
    tasks: Turns<Shared<TaskReads>>,
    wakes: Turns<Shared<WakeReads>>,
    loops: Mutex<HashMap<String, (i64, Instant, Answer)>>,
}

impl Share {
    pub(super) fn beside(views: &Views) -> Self {
        let cpus = std::thread::available_parallelism().map_or(1, usize::from);
        Self::with_members((cpus / 8).clamp(1, views::MAX_BUILDS / 2), views.clone())
    }

    fn with_members(members: usize, views: Views) -> Self {
        Self {
            members: Arc::new(Semaphore::new(members)),
            views,
            answers: Turns(Mutex::default()),
            tasks: Turns(Mutex::default()),
            wakes: Turns(Mutex::default()),
            loops: Mutex::default(),
        }
    }

    async fn permit(&self, lead: bool) -> Result<Permit, Failure> {
        let member = match lead {
            true => None,
            false => Some(self.members.clone().acquire_owned().await.map_err(broken)?),
        };
        Ok(Permit {
            _member: member,
            _turn: self.views.turn("full").await,
        })
    }

    async fn read(
        &self,
        key: &str,
        lead: bool,
        arrived: Instant,
        build: impl FnOnce() -> Result<Answer, Failure> + Send + 'static,
    ) -> Result<Answer, Failure> {
        let ready = async { Ok((self.permit(lead).await?, Instant::now(), ())) };
        self.answers.read(key, arrived, ready, |()| build()).await
    }

    async fn read_over<R: Send + 'static>(
        &self,
        common: &Turns<Shared<R>>,
        (key, lead, arrived): (&str, bool, Instant),
        open: impl FnOnce() -> Result<R, Failure> + Send + 'static,
        build: impl FnOnce(&R) -> Result<Answer, Failure> + Send + 'static,
    ) -> Result<Answer, Failure> {
        let ready = async {
            let opening = async {
                let permit = self.permit(lead).await?;
                let started = Instant::now();
                Ok((permit, started, started))
            };
            let lane = if lead { "leads" } else { "members" };
            let common = common.read(lane, arrived, opening, |started| {
                Ok((started, Arc::new(tokio::sync::Mutex::new(open()?))))
            });
            let (started, reads) = common.await?;
            let reads = reads.lock_owned().await;
            Ok((self.permit(lead).await?, started, reads))
        };
        self.answers
            .read(key, arrived, ready, move |reads| build(&reads))
            .await
    }
}

const LOOP_AGE: Duration = Duration::from_secs(60);

#[derive(Clone, Debug, Default, serde::Deserialize)]
pub(super) struct Loops {
    pub(super) rows: Option<String>,
    worker: Option<String>,
    work: Option<String>,
}

impl Loops {
    fn asked(self) -> Option<WorkerRows> {
        match (self.rows.as_deref(), self.worker) {
            (Some("resume"), None) => Some(WorkerRows::Resume),
            (Some("readings"), None) => Some(WorkerRows::Readings),
            (None, Some(name)) => Some(WorkerRows::Worker {
                name,
                work: self.work.unwrap_or_default(),
            }),
            _ => None,
        }
    }
}

pub(super) async fn workers(
    app: Arc<App>,
    actor: Actor,
    loops: Loops,
    headers: &axum::http::HeaderMap,
) -> Result<Response, (StatusCode, Json<Value>)> {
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
        let digest = crate::storage::digest(view.to_string().as_bytes());
        let answer = Arc::new(Ready::new(format!("\"{digest}\""), &view)?);
        if let Some(revision) = revision {
            loops().insert(key, (revision, now, answer.clone()));
        }
        Ok(answer)
    })
    .await?;
    respond(answer, None, headers).await.map_err(refuse)
}

pub(super) async fn wake(
    app: Arc<App>,
    actor: Actor,
    headers: &axum::http::HeaderMap,
) -> Result<Response, (StatusCode, Json<Value>)> {
    let key = format!("wake {:?}", actor.0);
    let (opened, source) = (app.clone(), app.clone());
    let open = move || WakeReads::open(&opened.root).map_err(|e| failure(e.as_ref()));
    let build = move |reads: &WakeReads| {
        let view = reads.view(&source.root, &actor.0);
        view.and_then(|view| {
            let tag = format!(
                "\"{}\"",
                crate::storage::digest(view.to_string().as_bytes())
            );
            Ready::new(tag, &view)
        })
        .map(Arc::new)
        .map_err(|e| failure(e.as_ref()))
    };
    let asked = (key.as_str(), false, Instant::now());
    let answer = app.share.read_over(&app.share.wakes, asked, open, build);
    respond(answer.await.map_err(refuse)?, None, headers)
        .await
        .map_err(refuse)
}

pub(super) async fn read(
    app: Arc<App>,
    actor: Actor,
    selection: Selection,
    kind: &'static str,
    known: Option<String>,
    screen: ScreenHeaders,
    headers: &axum::http::HeaderMap,
) -> Result<Response, (StatusCode, Json<Value>)> {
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
        let lead = actor.0 == "commander"
            || lifecycle::main_session(&db)?.as_deref() == Some(actor.0.as_str());
        let Some(known) = known else {
            return Ok((lead, None));
        };
        let (tag, _) = build(
            &app,
            &actor,
            &selection,
            kind,
            Some("*"),
            &screen,
            Under::Alone,
        )?;
        Ok((lead, (known == "*" || known.contains(&tag)).then_some(tag)))
    })
    .await?;
    if let Some(tag) = same {
        let head = [("etag", tag), ("vary", VARY.into())];
        return Ok((StatusCode::NOT_MODIFIED, head).into_response());
    }
    let task = selection.task.is_some();
    let source = app.clone();
    let make = move |under: Under<'_>| {
        build(&source, &actor, &selection, kind, None, &screen, under)
            .and_then(|(tag, view)| Ready::new(tag, &view.ok_or("Missing view")?))
            .map(Arc::new)
            .map_err(|e| failure(e.as_ref()))
    };
    let answer = if task {
        let opened = app.clone();
        let open = move || {
            TaskReads::open(&opened.root, opened.revision()).map_err(|e| failure(e.as_ref()))
        };
        let make = move |tasks: &TaskReads| make(Under::Tasks(tasks));
        let asked = (key.as_str(), lead, arrived);
        app.share
            .read_over(&app.share.tasks, asked, open, make)
            .await
    } else {
        app.share
            .read(&key, lead, arrived, move || make(Under::Alone))
            .await
    };
    respond(answer.map_err(refuse)?, None, headers)
        .await
        .map_err(refuse)
}

#[cfg(test)]
#[path = "share_tests.rs"]
mod tests;
