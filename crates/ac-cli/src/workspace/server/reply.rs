use super::state::VARY;
use super::views::Ready;
use super::{IntoResponse, Json, Response, StatusCode, json};

pub(super) fn accepts_gzip(headers: &axum::http::HeaderMap) -> bool {
    headers
        .get_all("accept-encoding")
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(','))
        .any(|coding| {
            let mut parts = coding.split(';');
            parts
                .next()
                .is_some_and(|name| name.trim().eq_ignore_ascii_case("gzip"))
                && parts.all(|param| {
                    param
                        .trim()
                        .strip_prefix("q=")
                        .and_then(|q| q.trim().parse::<f32>().ok())
                        .is_none_or(|q| q > 0.0)
                })
        })
}

pub(super) fn respond(
    ready: &Ready,
    known: Option<&axum::http::HeaderValue>,
    headers: &axum::http::HeaderMap,
) -> Response {
    let vary = format!("{VARY}, Accept-Encoding");
    if known.is_some_and(|known| known.to_str().is_ok_and(|known| known.contains(&ready.tag))) {
        return (
            StatusCode::NOT_MODIFIED,
            [("etag", ready.tag.clone()), ("vary", vary)],
        )
            .into_response();
    }
    let gzip = accepts_gzip(headers);
    let body = if gzip {
        ready.gzip.clone()
    } else {
        match ready.raw() {
            Ok(raw) => raw.into(),
            Err(e) => {
                return (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(json!({"error": e.to_string()})),
                )
                    .into_response();
            }
        }
    };
    let mut response = (
        [
            ("content-type", "application/json".to_owned()),
            ("etag", ready.tag.clone()),
            ("vary", vary),
        ],
        body,
    )
        .into_response();
    if gzip {
        response.headers_mut().insert(
            axum::http::header::CONTENT_ENCODING,
            axum::http::HeaderValue::from_static("gzip"),
        );
    }
    response
}
