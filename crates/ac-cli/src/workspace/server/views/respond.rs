use super::super::response_perf::RawBytes;
use super::{Arc, Failure, IntoResponse, Ready, Response, StatusCode, Value, broken, json};

pub(super) fn still_building() -> Failure {
    let body = json!({"building": true, "error": "The board is still being prepared; it is read again shortly."});
    (StatusCode::SERVICE_UNAVAILABLE, body)
}

pub(in crate::workspace::server) fn building(status: StatusCode, body: &Value) -> bool {
    status == StatusCode::SERVICE_UNAVAILABLE && body["building"] == true
}

pub(super) fn takes_gzip(headers: &axum::http::HeaderMap) -> bool {
    headers
        .get_all("accept-encoding")
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(','))
        .any(|coding| {
            let mut parts = coding.split(';').map(str::trim);
            parts
                .next()
                .is_some_and(|name| name.eq_ignore_ascii_case("gzip"))
                && parts
                    .filter_map(|param| param.strip_prefix("q=")?.parse::<f32>().ok())
                    .all(|q| q > 0.0)
        })
}

pub(in crate::workspace::server) async fn respond(
    ready: Arc<Ready>,
    known: Option<&str>,
    headers: &axum::http::HeaderMap,
) -> Result<Response, Failure> {
    let tag = [
        ("etag", ready.tag.clone()),
        ("ac-base", ready.body.clone()),
        ("vary", super::super::state::VARY.into()),
    ];
    if known.is_some_and(|known| known.contains(&ready.tag)) {
        return Ok((StatusCode::NOT_MODIFIED, tag).into_response());
    }
    let json = [("content-type", "application/json")];
    if takes_gzip(headers) {
        let mut response = (tag, json, ready.gzip.clone()).into_response();
        response
            .extensions_mut()
            .insert(RawBytes(ready.raw_bytes()));
        let fields = response.headers_mut();
        fields.insert("content-encoding", "gzip".parse().map_err(broken)?);
        fields.append("vary", "accept-encoding".parse().map_err(broken)?);
        return Ok(response);
    }
    let raw = tokio::task::spawn_blocking(move || ready.raw())
        .await
        .map_err(broken)?
        .map_err(broken)?;
    Ok((tag, json, raw).into_response())
}
