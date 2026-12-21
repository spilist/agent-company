//! One bounded place where snapshot answers are built.
//!
//! A build costs seconds of CPU and hundreds of megabytes, so readers that arrive together must
//! not each start one. The same read is built once and its bytes are handed to everyone it is
//! fresh for; different reads take turns. The commander and main have turns of their own.
use super::{App, Arc, StatusCode, Value, json};
use crate::workspace::store::TaskReads;
use axum::body::Bytes;
use std::{
    collections::HashMap,
    sync::{Mutex, Weak},
    time::Instant,
};
use tokio::sync::{OwnedMutexGuard, OwnedSemaphorePermit, Semaphore};

pub(super) type Failure = (StatusCode, Value);

#[derive(Clone, Debug)]
pub(super) struct Answer {
    pub tag: String,
    pub gzip: Bytes,
}

/// The last build of one read. `started` precedes every input the build looked at.
struct Built<T> {
    started: Instant,
    made: Result<T, Failure>,
}

type Turn<T> = tokio::sync::Mutex<Option<Built<T>>>;

/// The common part of task reads, used by one of them at a time.
pub(super) type Tasks = Arc<tokio::sync::Mutex<TaskReads>>;

/// Only readers and running builds own a turn, so what was made, with the transaction it may
/// hold open, goes when the last of them does, even if every reader has hung up.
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

    /// How many readers and builds own this turn now.
    #[cfg(test)]
    fn owners(&self, key: &str) -> usize {
        self.0
            .lock()
            .unwrap()
            .get(key)
            .map_or(0, Weak::strong_count)
    }

    /// Dropping this future while it waits starts nothing. Once a build runs, it keeps its turn
    /// and its permit to the end even if the reader has gone, so the bound counts real work.
    ///
    /// What was made serves a request only when it began after the request arrived. The tag is
    /// not enough: it answers "unchanged" to a page that already holds the view, and some inputs,
    /// such as fetched refs, are outside it.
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

    /// Different tasks share the costly common part and are then read from it one at a time.
    /// Waiting for that part or for its use holds no permit.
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

/// Encodes once for every reader. The whole snapshot is large and read on this machine or a
/// peer, so it favours speed; the screens cross a phone's link and favour size.
pub(super) fn encode(tag: String, view: &Value, whole: bool) -> crate::workspace::Result<Answer> {
    let level = if whole {
        flate2::Compression::fast()
    } else {
        flate2::Compression::default()
    };
    let mut out = std::io::BufWriter::with_capacity(
        64 << 10,
        flate2::write::GzEncoder::new(Vec::new(), level),
    );
    serde_json::to_writer(&mut out, view)?;
    let gzip = out.into_inner().map_err(|e| e.into_error())?.finish()?;
    Ok(Answer {
        tag,
        gzip: gzip.into(),
    })
}

fn accepts_gzip(headers: &axum::http::HeaderMap) -> bool {
    headers
        .get_all("accept-encoding")
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(','))
        .any(|coding| {
            let mut parts = coding.split(';').map(str::trim);
            parts.next().is_some_and(|n| n.eq_ignore_ascii_case("gzip"))
                && !parts.any(|p| {
                    p.strip_prefix("q=")
                        .and_then(|q| q.parse::<f32>().ok())
                        .is_some_and(|q| q <= 0.0)
                })
        })
}

/// A reader without gzip is rare and its bytes are large, so they are unpacked under a permit too.
pub(super) async fn respond(
    share: &Share,
    lead: bool,
    answer: Answer,
    headers: &axum::http::HeaderMap,
) -> Result<super::Response, Failure> {
    use super::IntoResponse;
    let head = [
        ("content-type", "application/json".to_owned()),
        ("etag", answer.tag),
        ("vary", "AC-View, Accept-Encoding".into()),
    ];
    if accepts_gzip(headers) {
        return Ok((head, [("content-encoding", "gzip")], answer.gzip).into_response());
    }
    let permit = share.permit(lead).await?;
    let raw = tokio::task::spawn_blocking(move || {
        use std::io::Read;
        let _permit = permit;
        let mut raw = Vec::new();
        flate2::read::GzDecoder::new(&answer.gzip[..]).read_to_end(&mut raw)?;
        std::io::Result::Ok(raw)
    });
    let raw = raw.await.map_err(internal)?.map_err(internal)?;
    Ok((head, raw).into_response())
}

/// Reads under the commander's and main's own turns, whatever the members are waiting for.
pub(super) fn lead(app: &App, actor: &str) -> crate::workspace::Result<bool> {
    if actor == "commander" {
        return Ok(true);
    }
    let db = crate::storage::read_database(&app.root.join("journal.sqlite3"))?;
    Ok(crate::workspace::lifecycle::main_session(&db)?.as_deref() == Some(actor))
}

#[cfg(test)]
#[path = "share_tests.rs"]
mod tests;
