use super::{Body, HeaderValue, HttpRequest, Next, Path, Response, State, StatusCode};
use axum::response::IntoResponse;

pub(super) fn policy_for(
    assets: &Path,
    overlord: &Option<(String, String)>,
) -> super::Result<HeaderValue> {
    Ok(HeaderValue::from_str(&policy(
        overlord,
        &script_hashes(assets)?,
    ))?)
}

/// The page's security policy; fonts come from the page itself and from overlord's origin, when one is configured.
fn script_hashes(assets: &Path) -> std::io::Result<String> {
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

fn policy(overlord: &Option<(String, String)>, hashes: &str) -> String {
    // Overlord's page may lend its fonts and show its embedded terminal in a frame; nothing else is loaded from it.
    let overlord = match overlord {
        Some((_, page)) if !page.is_empty() => {
            format!("font-src 'self' {page}; frame-src {page}; ")
        }
        _ => String::new(),
    };
    format!(
        "default-src 'self'; script-src 'self'{hashes}; style-src 'self' 'unsafe-inline'; img-src 'self' blob:; {overlord}connect-src 'self'; object-src 'none'; frame-ancestors 'none'; base-uri 'self'"
    )
}

pub(super) async fn apply(
    State(policy): State<HeaderValue>,
    request: HttpRequest<Body>,
    next: Next,
) -> Response {
    let immutable = request
        .uri()
        .path()
        .starts_with("/agent-company/_app/immutable/");
    let mut response = next.run(request).await;
    let cache = match response
        .headers()
        .get("content-type")
        .map(HeaderValue::as_bytes)
    {
        Some(b"text/css" | b"text/javascript" | b"application/javascript")
            if immutable && response.status() == StatusCode::OK =>
        {
            "private, max-age=31536000, immutable"
        }
        _ => "no-store",
    };
    let headers = response.headers_mut();
    for (name, value) in [
        ("cache-control", cache),
        ("x-content-type-options", "nosniff"),
        ("referrer-policy", "no-referrer"),
        ("x-frame-options", "DENY"),
    ] {
        headers.insert(name, HeaderValue::from_static(value));
    }
    headers.insert("content-security-policy", policy);
    response
}

pub(super) async fn page(
    app: std::sync::Arc<super::App>,
    uri: axum::http::Uri,
    index: Vec<u8>,
    headers: axum::http::HeaderMap,
) -> axum::response::Response {
    let accept = headers
        .get("accept")
        .and_then(|accept| accept.to_str().ok());
    if accept.is_some_and(|accept| accept.contains("text/html")) {
        app.views.opened(&uri);
        axum::response::Html(index).into_response()
    } else {
        axum::http::StatusCode::NOT_FOUND.into_response()
    }
}

#[cfg(test)]
mod tests {
    use super::{policy, script_hashes};

    #[test]
    fn policy_allows_only_the_built_bootstrap_hashes() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("design")).unwrap();
        let hash = "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=";
        std::fs::write(
            dir.path().join("index.html"),
            format!("<meta content=\"script-src 'self' 'sha256-{hash}'\">"),
        )
        .unwrap();
        std::fs::write(
            dir.path().join("design/index.html"),
            "<meta content=\"script-src 'self' 'sha256-bad' 'unsafe-inline'\">",
        )
        .unwrap();
        let hashes = script_hashes(dir.path()).unwrap();
        let policy = policy(&None, &hashes);
        assert!(policy.contains(&format!("script-src 'self' 'sha256-{hash}';")));
        assert!(!policy.contains("script-src 'self' 'unsafe-inline'"));
        assert!(!policy.contains("sha256-bad"));
    }

    #[test]
    fn only_the_configured_overlord_can_supply_fonts_and_frames() {
        let none = policy(&None, "");
        assert!(
            !none.contains("font-src") && !none.contains("frame-src"),
            "{none}"
        );
        let some = policy(
            &Some(("unix:/run".into(), "https://overlord.test".into())),
            "",
        );
        assert!(
            some.contains("font-src 'self' https://overlord.test; "),
            "{some}"
        );
        assert!(
            some.contains("default-src 'self'") && !some.contains('*'),
            "{some}"
        );
        assert!(some.contains("frame-src https://overlord.test; "), "{some}");
        // Nothing may frame the board itself.
        assert!(some.contains("frame-ancestors 'none'"), "{some}");
    }
}
