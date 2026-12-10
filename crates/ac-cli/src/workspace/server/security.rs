use axum::{
    body::Body,
    extract::State,
    http::{HeaderValue, Request as HttpRequest, StatusCode},
    middleware::Next,
    response::{IntoResponse, Response},
};
use std::path::Path;

/// The page's security policy; fonts come from the page itself and from overlord's origin, when one is configured.
pub(super) fn script_hashes(assets: &Path) -> std::io::Result<String> {
    let mut hashes = Vec::new();
    for page in ["index.html", "design/index.html"] {
        let html = match std::fs::read_to_string(assets.join(page)) {
            Ok(html) => html,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound && page != "index.html" => {
                continue;
            }
            Err(error) => return Err(error),
        };
        if let Some((_, rest)) = html.split_once("content=\"script-src ")
            && let Some((directives, _)) = rest.split_once('"')
        {
            for word in directives.split_whitespace() {
                if let Some(hash) = word
                    .strip_prefix("'sha256-")
                    .and_then(|s| s.strip_suffix('\''))
                    && hash.len() == 44
                    && hash
                        .bytes()
                        .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'+' | b'/' | b'='))
                {
                    hashes.push(format!(" 'sha256-{hash}'"));
                }
            }
        }
    }
    Ok(hashes.concat())
}

pub(super) fn policy(overlord: &Option<(String, String)>, hashes: &str) -> String {
    let fonts = match overlord {
        Some((_, page)) if !page.is_empty() => format!("font-src 'self' {page}; "),
        _ => String::new(),
    };
    format!(
        "default-src 'self'; script-src 'self'{hashes}; style-src 'self' 'unsafe-inline'; img-src 'self' blob:; {fonts}connect-src 'self'; object-src 'none'; frame-ancestors 'none'; base-uri 'self'"
    )
}

pub(super) async fn headers(
    State(policy): State<HeaderValue>,
    request: HttpRequest<Body>,
    next: Next,
) -> Response {
    let mut response = next.run(request).await;
    let headers = response.headers_mut();
    for (name, value) in [
        ("cache-control", "no-store"),
        ("x-content-type-options", "nosniff"),
        ("referrer-policy", "no-referrer"),
        ("x-frame-options", "DENY"),
    ] {
        headers.insert(name, HeaderValue::from_static(value));
    }
    headers.insert("content-security-policy", policy);
    response
}

pub(super) async fn page(index: Vec<u8>, headers: axum::http::HeaderMap) -> Response {
    let accept = headers
        .get("accept")
        .and_then(|accept| accept.to_str().ok());
    if accept.is_some_and(|accept| accept.contains("text/html")) {
        axum::response::Html(index).into_response()
    } else {
        StatusCode::NOT_FOUND.into_response()
    }
}
