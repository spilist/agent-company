//! A kept answer on the wire: its tag, its held gzip bytes, or the plain ones for other codings.
use super::{Arc, Failure, IntoResponse, Ready, Response, StatusCode, broken};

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
    let tag = [("etag", ready.tag.clone()), ("vary", "AC-View".into())];
    if known.is_some_and(|known| known.contains(&ready.tag)) {
        return Ok((StatusCode::NOT_MODIFIED, tag).into_response());
    }
    let json = [("content-type", "application/json")];
    if takes_gzip(headers) {
        let mut response = (tag, json, ready.gzip.clone()).into_response();
        let fields = response.headers_mut();
        fields.insert("content-encoding", "gzip".parse().map_err(broken)?);
        fields.append("vary", "accept-encoding".parse().map_err(broken)?);
        return Ok(response);
    }
    // The compression layer answers any other coding, or refuses it, as for every other read.
    let raw = tokio::task::spawn_blocking(move || ready.raw())
        .await
        .map_err(broken)?
        .map_err(broken)?;
    Ok((tag, json, raw).into_response())
}
