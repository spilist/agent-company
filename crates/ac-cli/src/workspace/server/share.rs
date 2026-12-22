use super::state::{ScreenHeaders, Selection, Under, VARY, build};
use super::views::{self, Failure, Ready, Views, broken, refuse, respond};
use super::{
    Actor, App, Arc, IntoResponse, Json, Response, StatusCode, Value, blocking_value, failure,
};
use crate::workspace::{lifecycle, store::TaskReads};
use std::{
    collections::HashMap,
    sync::{Mutex, Weak},
    time::Instant,
};
use tokio::sync::{OwnedSemaphorePermit, Semaphore};

type Answer = Arc<Ready>;

struct Built<T> {
    started: Instant,
    made: Result<T, Failure>,
}

type Turn<T> = tokio::sync::Mutex<Option<Built<T>>>;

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
    tasks: Turns<(Instant, Arc<tokio::sync::Mutex<TaskReads>>)>,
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

    async fn read_task(
        &self,
        key: &str,
        lead: bool,
        arrived: Instant,
        open: impl FnOnce() -> Result<TaskReads, Failure> + Send + 'static,
        build: impl FnOnce(&TaskReads) -> Result<Answer, Failure> + Send + 'static,
    ) -> Result<Answer, Failure> {
        let ready = async {
            let opening = async {
                let permit = self.permit(lead).await?;
                let started = Instant::now();
                Ok((permit, started, started))
            };
            let lane = if lead { "leads" } else { "members" };
            let common = self.tasks.read(lane, arrived, opening, |started| {
                Ok((started, Arc::new(tokio::sync::Mutex::new(open()?))))
            });
            let (started, tasks) = common.await?;
            let tasks = tasks.lock_owned().await;
            Ok((self.permit(lead).await?, started, tasks))
        };
        self.answers
            .read(key, arrived, ready, move |tasks| build(&tasks))
            .await
    }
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
    let level = match kind {
        "full" if !task => flate2::Compression::fast(),
        _ => flate2::Compression::default(),
    };
    let source = app.clone();
    let make = move |under: Under<'_>| {
        build(&source, &actor, &selection, kind, None, &screen, under)
            .and_then(|(tag, view)| Ready::packed(tag, &view.ok_or("Missing view")?, level))
            .map(Arc::new)
            .map_err(|e| failure(e.as_ref()))
    };
    let answer = if task {
        let opened = app.clone();
        let open = move || {
            TaskReads::open(&opened.root, opened.revision()).map_err(|e| failure(e.as_ref()))
        };
        let make = move |tasks: &TaskReads| make(Under::Tasks(tasks));
        app.share.read_task(&key, lead, arrived, open, make).await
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
