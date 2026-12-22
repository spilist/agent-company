use super::{
    Actor, App, Arc, Body, CompressionLayer, Extension, Json, Next, Response, Router, State,
    StatusCode, get, middleware,
};
use axum::http::Request;
use http_body::{Body as HttpBody, Frame};
use std::{
    convert::Infallible,
    path::{Path, PathBuf},
    pin::Pin,
    sync::{Mutex, mpsc},
    task::{Context, Poll},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

mod model;
pub(in crate::workspace) use model::condition;
use model::{Report, Sample};

#[derive(Clone)]
pub(super) struct Monitor {
    sender: mpsc::SyncSender<Sample>,
    report: Arc<Mutex<Report>>,
}

impl Monitor {
    pub(super) fn start(root: &Path) -> Self {
        let path = root.join("evidence/board-response-perf.json");
        let report: Report = std::fs::read(&path)
            .ok()
            .and_then(|v| serde_json::from_slice(&v).ok())
            .unwrap_or_default();
        let report = Arc::new(Mutex::new(report));
        let copy = report.clone();
        let (sender, receiver) = mpsc::sync_channel::<Sample>(128);
        std::thread::spawn(move || {
            while let Ok(sample) = receiver.recv() {
                if let Ok(mut data) = copy.lock() {
                    data.add(sample);
                    if let Err(error) = persist(&path, &data) {
                        eprintln!("Cannot persist board response metrics: {error}");
                    }
                }
            }
        });
        Self { sender, report }
    }
    fn record(&self, sample: Sample) {
        let _ = self.sender.try_send(sample);
    }
    fn read(&self, trend: bool) -> serde_json::Value {
        let view = |r: &Report| if trend { r.trend(now()) } else { r.view(now()) };
        self.report
            .lock()
            .map(|d| view(&d))
            .unwrap_or_else(|_| view(&Report::default()))
    }
}

fn persist(path: &PathBuf, data: &Report) -> super::super::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, serde_json::to_vec(data)?)?;
    std::fs::rename(tmp, path)?;
    Ok(())
}
fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}
fn ms(d: Duration) -> u64 {
    u64::try_from(d.as_micros().div_ceil(1000)).unwrap_or(u64::MAX)
}

#[derive(Clone, Copy)]
pub(super) struct BuildTime(u64);
impl BuildTime {
    pub(super) fn since(started: Instant) -> Self {
        Self(ms(started.elapsed()))
    }
}
#[derive(Clone, Copy)]
pub(super) struct RawBytes(pub(super) u64);
#[derive(Clone, Copy)]
struct RequestStart(Instant);

pub(super) fn routes(state: &Arc<App>) -> Router<Arc<App>> {
    let observed = middleware::from_fn_with_state(state.clone(), observe);
    Router::new()
        .route(
            "/state",
            get(super::state::snapshot)
                .layer::<_, Infallible>(middleware::from_fn(raw))
                .layer::<_, Infallible>(CompressionLayer::new())
                .layer::<_, Infallible>(observed),
        )
        .route("/response-performance", get(report))
        .route("/response-performance/trend", get(trend))
}

pub(super) async fn start(mut request: Request<Body>, next: Next) -> Response {
    request
        .extensions_mut()
        .insert(RequestStart(Instant::now()));
    next.run(request).await
}

async fn raw(request: Request<Body>, next: Next) -> Response {
    let mut response = next.run(request).await;
    if response.extensions().get::<RawBytes>().is_none()
        && let Some(size) = response.body().size_hint().exact()
    {
        response.extensions_mut().insert(RawBytes(size));
    }
    response
}

struct Unanswered {
    monitor: Monitor,
    view: Option<String>,
    start: Instant,
}

impl Drop for Unanswered {
    fn drop(&mut self) {
        let waited = ms(self.start.elapsed());
        if let Some(view) = self.view.take().filter(|_| waited > model::BUDGET_MS) {
            self.monitor.record(Sample {
                at: now(),
                view,
                encoding: model::BUILDING.into(),
                build_ms: waited,
                first_ms: waited,
                raw_bytes: 0,
                encoded_bytes: 0,
            });
        }
    }
}

async fn answered<T>(
    monitor: &Monitor,
    view: Option<String>,
    start: Instant,
    answer: impl Future<Output = T>,
) -> T {
    let mut unanswered = Unanswered {
        monitor: monitor.clone(),
        view,
        start,
    };
    let answer = answer.await;
    unanswered.view = None;
    answer
}

async fn observe(State(app): State<Arc<App>>, request: Request<Body>, next: Next) -> Response {
    let start = request
        .extensions()
        .get::<RequestStart>()
        .map_or_else(Instant::now, |v| v.0);
    let actor = request.extensions().get::<Actor>().map(|a| a.0.as_str()) == Some("commander");
    let view = request
        .headers()
        .get("ac-view")
        .and_then(|h| h.to_str().ok())
        .unwrap_or("")
        .to_owned();
    let drawn = request.headers().contains_key("if-none-match");
    let eligible = actor
        && !(drawn && view == "first")
        && request.uri().query().is_none()
        && matches!(view.as_str(), "first" | "board")
        && !request.headers().contains_key("ac-refresh");
    let response = answered(
        &app.response_perf,
        eligible.then(|| view.clone()),
        start,
        next.run(request),
    )
    .await;
    let unready = response.status() == StatusCode::SERVICE_UNAVAILABLE;
    if !eligible || !(unready || response.status() == StatusCode::OK) {
        return response;
    }
    let encoding = if unready {
        model::BUILDING
    } else {
        let coding = response.headers().get("content-encoding");
        coding.and_then(|v| v.to_str().ok()).unwrap_or("identity")
    }
    .to_owned();
    let raw = response.extensions().get::<RawBytes>().map(|v| v.0);
    let build = response.extensions().get::<BuildTime>().map(|v| v.0);
    let (Some(raw_bytes), Some(build_ms)) = (raw, build) else {
        return response;
    };
    let first_ms = ms(start.elapsed());
    let (parts, body) = response.into_parts();
    let tracked = Counted {
        inner: body,
        bytes: 0,
        app,
        sample: Some(Sample {
            at: now(),
            view,
            encoding,
            build_ms,
            first_ms,
            raw_bytes,
            encoded_bytes: 0,
        }),
    };
    Response::from_parts(parts, Body::new(tracked))
}

struct Counted {
    inner: Body,
    bytes: u64,
    app: Arc<App>,
    sample: Option<Sample>,
}
impl Counted {
    fn finish(&mut self) {
        if let Some(mut sample) = self.sample.take() {
            sample.encoded_bytes = self.bytes;
            self.app.response_perf.record(sample);
        }
    }
}
impl HttpBody for Counted {
    type Data = axum::body::Bytes;
    type Error = axum::Error;
    fn poll_frame(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
    ) -> Poll<Option<Result<Frame<Self::Data>, Self::Error>>> {
        match Pin::new(&mut self.inner).poll_frame(cx) {
            Poll::Ready(Some(Ok(frame))) => {
                if let Some(bytes) = frame.data_ref() {
                    self.bytes = self.bytes.saturating_add(bytes.len() as u64);
                }
                if self.inner.is_end_stream() {
                    self.finish();
                }
                Poll::Ready(Some(Ok(frame)))
            }
            Poll::Ready(None) => {
                self.finish();
                Poll::Ready(None)
            }
            other => other,
        }
    }
    fn is_end_stream(&self) -> bool {
        false
    }
    fn size_hint(&self) -> http_body::SizeHint {
        self.inner.size_hint()
    }
}

async fn report(
    State(app): State<Arc<App>>,
    Extension(actor): Extension<Actor>,
) -> Result<Json<serde_json::Value>, StatusCode> {
    read(&app, &actor, false)
}

async fn trend(
    State(app): State<Arc<App>>,
    Extension(actor): Extension<Actor>,
) -> Result<Json<serde_json::Value>, StatusCode> {
    read(&app, &actor, true)
}

fn read(app: &App, actor: &Actor, trend: bool) -> Result<Json<serde_json::Value>, StatusCode> {
    if actor.0 != "commander" {
        return Err(StatusCode::FORBIDDEN);
    }
    Ok(Json(app.response_perf.read(trend)))
}

#[cfg(test)]
#[test]
fn a_reader_that_leaves_after_the_budget_counts_as_a_slow_read_and_an_early_one_does_not() {
    let root = tempfile::tempdir().unwrap();
    let monitor = Monitor::start(root.path());
    let left = |view: &str, waited: Duration| {
        let start = Instant::now().checked_sub(waited).unwrap();
        let mut read = Box::pin(answered(
            &monitor,
            Some(view.into()),
            start,
            std::future::pending::<()>(),
        ));
        let mut context = Context::from_waker(std::task::Waker::noop());
        assert!(read.as_mut().poll(&mut context).is_pending());
    };
    left("board", Duration::ZERO);
    left("first", Duration::from_secs(40));
    let trend = || monitor.read(true)["trend"].clone();
    let deadline = Instant::now() + Duration::from_secs(10);
    while trend().as_array().unwrap().is_empty() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(5));
    }
    let seen = trend();
    assert_eq!(seen.as_array().unwrap().len(), 1, "{seen}");
    assert_eq!(
        (&seen[0]["view"], &seen[0]["encoding"]),
        (&"first".into(), &"building".into())
    );
    assert!(seen[0]["first_ms"].as_u64().unwrap() >= 40_000);
}
