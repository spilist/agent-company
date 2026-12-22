use super::reply;
use super::state::{Prepared, ScreenHeaders, Selection, Source, build, unchanged};
use super::views::{self, Ready};
use super::{
    Actor, App, Arc, Json, Response, StatusCode, Value, blocking_value, failure, json, store,
};
use crate::workspace::store::TaskReads;
use std::{
    collections::HashMap,
    sync::{Mutex, Weak},
    time::Instant,
};
use tokio::sync::{OwnedMutexGuard, OwnedSemaphorePermit, Semaphore};

pub(super) type Failure = (StatusCode, Value);

pub(super) type Answer = Arc<Ready>;

struct Built<T> {
    started: Instant,
    made: Result<T, Failure>,
}

type Turn<T> = tokio::sync::Mutex<Option<Built<T>>>;

pub(super) type Tasks = Arc<tokio::sync::Mutex<TaskReads>>;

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

    #[cfg(test)]
    fn owners(&self, key: &str) -> usize {
        self.0
            .lock()
            .unwrap()
            .get(key)
            .map_or(0, Weak::strong_count)
    }

    async fn read<B>(
        &self,
        key: &str,
        arrived: Instant,
        ready: impl Future<Output = Result<(OwnedSemaphorePermit, Instant, B), Failure>>,
        build: impl FnOnce(B) -> Result<T, Failure> + Send + 'static,
    ) -> Result<T, Failure>
    where
        B: Send + 'static,
    {
        let turn = self.turn(key).lock_owned().await;
        take(turn, arrived, ready, build).await
    }
}

async fn take<T: Clone + Send + 'static, B: Send + 'static>(
    mut turn: OwnedMutexGuard<Option<Built<T>>>,
    arrived: Instant,
    ready: impl Future<Output = Result<(OwnedSemaphorePermit, Instant, B), Failure>>,
    build: impl FnOnce(B) -> Result<T, Failure> + Send + 'static,
) -> Result<T, Failure> {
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
    .map_err(internal)?
}

pub(super) struct Share {
    members: Arc<Semaphore>,
    leads: Arc<Semaphore>,
    answers: Turns<Answer>,
    tasks: Turns<(Instant, Tasks)>,
}

impl Default for Share {
    fn default() -> Self {
        let cpus = std::thread::available_parallelism().map_or(1, usize::from);
        Self::with_turns((cpus / 8).clamp(1, 4), 2)
    }
}

impl Share {
    fn with_turns(members: usize, leads: usize) -> Self {
        Self {
            members: Arc::new(Semaphore::new(members)),
            leads: Arc::new(Semaphore::new(leads)),
            answers: Turns(Mutex::default()),
            tasks: Turns(Mutex::default()),
        }
    }

    async fn permit(&self, lead: bool) -> Result<OwnedSemaphorePermit, Failure> {
        let lane = if lead { &self.leads } else { &self.members };
        lane.clone().acquire_owned().await.map_err(internal)
    }

    pub async fn read(
        &self,
        key: &str,
        lead: bool,
        arrived: Instant,
        build: impl FnOnce() -> Result<Answer, Failure> + Send + 'static,
    ) -> Result<Answer, Failure> {
        let ready = async { Ok((self.permit(lead).await?, Instant::now(), ())) };
        self.answers.read(key, arrived, ready, |()| build()).await
    }

    pub async fn read_task(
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
            let lane = if lead { "lead" } else { "members" };
            let common = self.tasks.read(lane, arrived, opening, |started| {
                Ok((started, Arc::new(tokio::sync::Mutex::new(open()?))))
            });
            let (started, tasks) = common.await?;
            let tasks = tasks.lock_owned().await;
            Ok((self.permit(lead).await?, started, tasks))
        };
        let read = self
            .answers
            .read(key, arrived, ready, move |tasks| build(&tasks));
        read.await
    }
}

fn internal(error: impl std::fmt::Display) -> Failure {
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        json!({"error": error.to_string()}),
    )
}

async fn respond(
    share: &Share,
    lead: bool,
    answer: Answer,
    headers: axum::http::HeaderMap,
) -> Result<Response, Failure> {
    if reply::accepts_gzip(&headers) {
        return Ok(reply::respond(&answer, None, &headers));
    }
    let permit = share.permit(lead).await?;
    tokio::task::spawn_blocking(move || {
        let _permit = permit;
        reply::respond(&answer, None, &headers)
    })
    .await
    .map_err(internal)
}

fn is_lead(app: &App, actor: &str) -> crate::workspace::Result<bool> {
    if actor == "commander" {
        return Ok(true);
    }
    let db = crate::storage::read_database(&app.root.join("journal.sqlite3"))?;
    Ok(crate::workspace::lifecycle::main_session(&db)?.as_deref() == Some(actor))
}

pub(super) async fn in_turn(
    app: Arc<App>,
    actor: Actor,
    selection: Selection,
    kind: &'static str,
    known: Option<axum::http::HeaderValue>,
    screen: ScreenHeaders,
    headers: axum::http::HeaderMap,
) -> std::result::Result<Response, (StatusCode, Json<Value>)> {
    let arrived = std::time::Instant::now();
    let (asking, reader, wanted, shape) = (
        app.clone(),
        actor.clone(),
        selection.clone(),
        screen.clone(),
    );
    let (lead, tag) = blocking_value(move || {
        let lead = is_lead(&asking, &reader.0)?;
        let Some(known) = known else {
            return Ok((lead, None));
        };
        let from = Source::Tag;
        let answer = build(&asking, &reader, &wanted, kind, Some(&known), &shape, from)?;
        let Prepared::NotModified { tag } = answer else {
            return Err("a tag comparison made a view".into());
        };
        let same = known.to_str().is_ok_and(|known| known.contains(&tag));
        Ok((lead, same.then_some(tag)))
    })
    .await?;
    if let Some(tag) = tag {
        return Ok(unchanged(tag));
    }
    let key = format!("{kind} {:?} {selection:?} {}", actor.0, screen.key());
    let narrowed = selection.task.is_some();
    let source = app.clone();
    let answer = move |from: Source<'_>| {
        views::ready(&source, &actor, &selection, kind, &screen, from)
            .and_then(|ready| Ok(Arc::new(ready.ok_or("Missing view")?)))
            .map_err(|e| failure(e.as_ref()))
    };
    let answered = async {
        let answer = if narrowed {
            let opened = app.clone();
            let open = move || {
                store::TaskReads::open(&opened.root, opened.revision())
                    .map_err(|e| failure(e.as_ref()))
            };
            let build = move |tasks: &store::TaskReads| answer(Source::Tasks(tasks));
            app.share.read_task(&key, lead, arrived, open, build).await
        } else {
            let build = move || answer(Source::Store);
            app.share.read(&key, lead, arrived, build).await
        };
        respond(&app.share, lead, answer?, headers).await
    };
    answered
        .await
        .map_err(|(status, body)| (status, Json(body)))
}

#[cfg(test)]
#[path = "share_tests.rs"]
mod tests;
