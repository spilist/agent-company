use super::{Actor, App, Arc, Body, Extension, Json, Next, Response, State, StatusCode};
use axum::http::Request;
use http_body::{Body as HttpBody, Frame};
use serde::{Deserialize, Serialize};
use std::{
    path::{Path, PathBuf},
    pin::Pin,
    sync::{Mutex, mpsc},
    task::{Context, Poll},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

const LIMIT: usize = 120;
const SPACING: i64 = 10;
const STALE: i64 = 48 * 3600;

#[derive(Clone, Debug, Deserialize, Serialize)]
pub(super) struct Sample {
    at: i64,
    view: String,
    encoding: String,
    build_ms: u64,
    first_ms: u64,
    raw_bytes: u64,
    encoded_bytes: u64,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub(super) struct Report {
    #[serde(default)]
    level: String,
    #[serde(default)]
    latency_level: u64,
    #[serde(default)]
    size_level: u64,
    samples: Vec<Sample>,
}

impl Report {
    fn add(&mut self, sample: Sample) {
        if self
            .samples
            .iter()
            .rev()
            .find(|s| s.view == sample.view && s.encoding == sample.encoding)
            .is_some_and(|last| sample.at.saturating_sub(last.at) < SPACING)
        {
            return;
        }
        self.samples.push(sample);
        if self.samples.len() > LIMIT {
            self.samples.remove(0);
        }
        fn advance(level: &mut u64, samples: Vec<&Sample>, value: impl Fn(&Sample) -> f64) {
            let valid = samples.len() == 2
                && (SPACING..=STALE).contains(&samples[0].at.saturating_sub(samples[1].at));
            *level = crate::workspace::duty::generated::budget_step(
                *level,
                valid,
                valid && samples.iter().all(|s| value(s) > 1.0),
                valid && samples.iter().all(|s| value(s) > 0.5),
                valid && samples.iter().all(|s| value(s) <= 0.5),
            );
        }
        let first = || self.samples.iter().rev().filter(|s| s.view == "first");
        advance(&mut self.latency_level, first().take(2).collect(), |s| {
            s.first_ms as f64 / 300.0
        });
        advance(
            &mut self.size_level,
            first().filter(|s| s.encoding == "gzip").take(2).collect(),
            |s| s.encoded_bytes as f64 / 1_000_000.0,
        );
        self.level = if self.latency_level == 3 || self.size_level == 3 {
            "attention"
        } else if self.latency_level == 2 || self.size_level == 2 {
            "warning"
        } else if self.latency_level == 1 && self.size_level == 1 {
            "ok"
        } else {
            "unknown"
        }
        .into();
    }
}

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
    fn view(&self) -> serde_json::Value {
        let data = self.report.lock().map(|d| d.clone()).unwrap_or_default();
        let now = now();
        let stale = data
            .samples
            .iter()
            .rev()
            .find(|s| s.view == "first" && s.encoding == "gzip")
            .is_some_and(|s| now.saturating_sub(s.at) > STALE);
        serde_json::json!({"level": if data.level.is_empty() { "unknown" } else { &data.level }, "stale": stale, "samples": data.samples})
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
        && view == "first"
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

pub(super) async fn report(
    State(app): State<Arc<App>>,
    Extension(actor): Extension<Actor>,
) -> Result<Json<serde_json::Value>, StatusCode> {
    if actor.0 != "commander" {
        return Err(StatusCode::FORBIDDEN);
    }
    Ok(Json(app.response_perf.view()))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sample(at: i64, first_ms: u64, encoded_bytes: u64, encoding: &str) -> Sample {
        Sample {
            at,
            view: "first".into(),
            encoding: encoding.into(),
            build_ms: 12,
            first_ms,
            raw_bytes: 2_000_000,
            encoded_bytes,
        }
    }
    #[test]
    fn budgets_require_separate_readings_and_clear_after_recovery() {
        let mut report = Report::default();
        report.add(sample(10, 500, 1_100_000, "gzip"));
        assert_eq!(report.level, "unknown");
        report.add(sample(11, 500, 1_100_000, "gzip"));
        assert_eq!(report.samples.len(), 1);
        report.add(sample(20, 500, 1_100_000, "gzip"));
        assert_eq!(report.level, "attention");
        report.add(sample(30, 100, 400_000, "gzip"));
        assert_eq!(report.level, "attention");
        report.add(sample(40, 100, 400_000, "gzip"));
        assert_eq!(report.level, "ok");
        report.add(sample(50, 200, 600_000, "gzip"));
        report.add(sample(60, 200, 600_000, "gzip"));
        assert_eq!(report.level, "warning");
    }
    #[test]
    fn other_encodings_cannot_clear_gzip_size_breach() {
        let mut report = Report::default();
        report.add(sample(10, 100, 1_100_000, "gzip"));
        report.add(sample(20, 100, 1_100_000, "gzip"));
        report.add(sample(30, 100, 100_000, "zstd"));
        report.add(sample(40, 100, 100_000, "zstd"));
        assert_eq!(report.level, "attention");
    }
}
