use super::{Actor, App, Arc, Body, Extension, Json, Next, Response, State, StatusCode};
use axum::http::Request;
use http_body::{Body as HttpBody, Frame};
use std::{
    path::{Path, PathBuf},
    pin::Pin,
    sync::{Mutex, mpsc},
    task::{Context, Poll},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

mod model;
pub(in crate::workspace) use model::condition;
use model::{Report, Sample};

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
pub(super) struct BuildTime(pub u64);
#[derive(Clone, Copy)]
struct RawBytes(u64);
#[derive(Clone, Copy)]
struct RequestStart(Instant);

pub(super) async fn start(mut request: Request<Body>, next: Next) -> Response {
    request
        .extensions_mut()
        .insert(RequestStart(Instant::now()));
    next.run(request).await
}

pub(super) async fn raw(request: Request<Body>, next: Next) -> Response {
    let mut response = next.run(request).await;
    if let Some(size) = response.body().size_hint().exact() {
        response.extensions_mut().insert(RawBytes(size));
    }
    response
}

pub(super) async fn observe(
    State(app): State<Arc<App>>,
    mut request: Request<Body>,
    next: Next,
) -> Response {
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
    let eligible =
        actor && request.uri().query().is_none() && matches!(view.as_str(), "first" | "board");
    if eligible
        && request
            .headers()
            .get("accept-encoding")
            .and_then(|v| v.to_str().ok())
            .is_some_and(accepts_gzip)
    {
        request.headers_mut().insert(
            "accept-encoding",
            axum::http::HeaderValue::from_static("gzip"),
        );
    }
    let response = next.run(request).await;
    if !eligible || response.status() != StatusCode::OK {
        return response;
    }
    let encoding = response
        .headers()
        .get("content-encoding")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("identity")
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

fn accepts_gzip(header: &str) -> bool {
    header.split(',').any(|part| {
        let mut parts = part.trim().split(';');
        if !parts
            .next()
            .is_some_and(|name| name.trim().eq_ignore_ascii_case("gzip"))
        {
            return false;
        }
        parts
            .filter_map(|parameter| parameter.trim().split_once('='))
            .filter(|(name, _)| name.trim().eq_ignore_ascii_case("q"))
            .all(|(_, value)| {
                value
                    .trim()
                    .parse::<f32>()
                    .is_ok_and(|q| q > 0.0 && q <= 1.0)
            })
    })
}

struct Counted {
    inner: Body,
    bytes: u64,
    app: Arc<App>,
    sample: Option<Sample>,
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
                Poll::Ready(Some(Ok(frame)))
            }
            Poll::Ready(None) => {
                if let Some(mut sample) = self.sample.take() {
                    sample.encoded_bytes = self.bytes;
                    self.app.response_perf.record(sample);
                }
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

/// The status the collapsed board panel polls.
pub(super) async fn report(
    State(app): State<Arc<App>>,
    Extension(actor): Extension<Actor>,
) -> Result<Json<serde_json::Value>, StatusCode> {
    read(&app, &actor, false)
}

/// The status with one capped daily trend, read when the panel is opened.
pub(super) async fn trend(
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
