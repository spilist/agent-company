//! HTTP request parsing, response builders, and header helpers.

use std::collections::HashMap;
use std::io::Read;

use serde_json::{Value, json};
use tiny_http::{Header, Request, Response};

pub(super) type Resp = Response<std::io::Cursor<Vec<u8>>>;

pub(super) fn origin_of(url: &str) -> Option<(String, String)> {
    // returns (origin, host[:port])
    let (scheme, rest) = url.split_once("://")?;
    let hostport = rest.split('/').next()?.to_string();
    Some((format!("{scheme}://{hostport}"), hostport))
}

pub(super) fn header<'a>(req: &'a Request, name: &str) -> Option<&'a str> {
    req.headers()
        .iter()
        .find(|h| h.field.as_str().as_str().eq_ignore_ascii_case(name))
        .map(|h| h.value.as_str())
}

pub(super) fn percent_decode(s: &str) -> String {
    // Exactly two hex digits: `from_str_radix` would also accept a sign ("%+5").
    let hex = |c: u8| (c as char).to_digit(16).map(|d| d as u8);
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        match (
            b[i],
            b.get(i + 1).copied().and_then(hex),
            b.get(i + 2).copied().and_then(hex),
        ) {
            (b'%', Some(high), Some(low)) => {
                out.push(high << 4 | low);
                i += 3;
            }
            (c, _, _) => {
                out.push(if c == b'+' { b' ' } else { c });
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

pub(super) fn query(url: &str) -> HashMap<String, String> {
    url.split_once('?')
        .map(|(_, q)| {
            q.split('&')
                .filter_map(|kv| kv.split_once('='))
                .map(|(k, v)| (percent_decode(k), percent_decode(v)))
                .collect()
        })
        .unwrap_or_default()
}

/// What a GET under `/view/` or `/ext/` asks for. A previewed document runs in a
/// sandbox, so its requests for its own files carry `Origin: null` (or no origin), a
/// cross-site label and no referrer: exactly what a sandboxed frame on any other
/// site sends. The address therefore has to carry the proof. Each of these paths
/// starts with this daemon's key, which a page learns only by being navigated to:
/// the redirect answers nothing but a navigation, whose answer the page that
/// started it cannot read, and relative links in the document then keep the key.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Sandboxed<'a> {
    /// `<pane>/<absolute path>` of a file to preview.
    View(&'a str),
    /// `<extension id>/<asset path>` of a previewer extension.
    Ext(&'a str),
    /// The shared stylesheet, the same for everyone and linked by an absolute path.
    Theme,
    /// A navigation to an address without the key: where to send it.
    Redirect(String),
    Refused,
}

fn is_view_key(segment: &str) -> bool {
    segment.len() == 32 && segment.bytes().all(|b| b.is_ascii_hexdigit())
}

fn same_key(segment: &str, key: &str) -> bool {
    segment.len() == key.len() && segment.bytes().zip(key.bytes()).fold(0, |diff, (a, b)| diff | (a ^ b)) == 0
}

pub(super) fn sandboxed<'a>(url: &'a str, key: &str, navigating: bool) -> Sandboxed<'a> {
    let (path, query) = url.find('?').map_or((url, ""), |at| url.split_at(at));
    if path == "/ext/theme.css" {
        return Sandboxed::Theme;
    }
    let Some(prefix) = ["/view/", "/ext/"].into_iter().find(|prefix| path.starts_with(prefix)) else {
        return Sandboxed::Refused;
    };
    let rest = &path[prefix.len()..];
    match rest.split_once('/') {
        Some((segment, tail)) if same_key(segment, key) => {
            if prefix == "/view/" {
                Sandboxed::View(tail)
            } else {
                Sandboxed::Ext(tail)
            }
        }
        _ if !navigating => Sandboxed::Refused,
        // A key from before a restart is replaced, so an open preview can be reloaded. A pane
        // is a number and never has this shape; an extension id can, so `/ext/` keeps it.
        Some((segment, tail)) if prefix == "/view/" && is_view_key(segment) => {
            Sandboxed::Redirect(format!("{prefix}{key}/{tail}{query}"))
        }
        _ => Sandboxed::Redirect(format!("{prefix}{key}/{rest}{query}")),
    }
}

/// 128 random bits in hex, new at every start.
pub(super) fn new_view_key() -> String {
    let mut bytes = [0u8; 16];
    if let Err(e) = getrandom::getrandom(&mut bytes) {
        eprintln!("overlord: no random source for the preview key: {e}");
        std::process::exit(1);
    }
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

pub(super) fn add_header<R: Read>(resp: &mut Response<R>, name: &str, value: &str) {
    if let Ok(h) = Header::from_bytes(name, value) {
        resp.add_header(h);
    }
}

pub(super) fn with_headers<R: Read>(mut resp: Response<R>, headers: &[(&str, &str)]) -> Response<R> {
    for &(name, value) in headers {
        add_header(&mut resp, name, value);
    }
    resp
}

pub(super) fn gzip_text(mut resp: Resp, req: &Request) -> Resp {
    let value = |name: &'static str| resp.headers().iter().find(|h| h.field.equiv(name));
    let text = value("Content-Type").is_some_and(|h| {
        let mime = h.value.as_str();
        mime.starts_with("text/") || mime.starts_with("application/json")
    });
    if !text || value("Content-Encoding").is_some() {
        return resp;
    }
    add_header(&mut resp, "Vary", "Accept-Encoding");
    if !crate::gzip::accepted(req) {
        return resp;
    }
    let status = resp.status_code();
    let headers = resp.headers().to_vec();
    let body = resp.into_reader().into_inner();
    let packed = crate::gzip::whole(&body);
    let gzipped = packed.is_some();
    let mut out = Response::from_data(packed.unwrap_or(body)).with_status_code(status);
    for h in headers {
        out.add_header(h);
    }
    if gzipped {
        add_header(&mut out, "Content-Encoding", "gzip");
    }
    out
}

pub(super) fn json_resp(code: u16, v: &Value) -> Resp {
    with_headers(
        Response::from_data(v.to_string().into_bytes()).with_status_code(code),
        &[("Content-Type", "application/json")],
    )
}

pub(super) fn err(code: u16, m: &str) -> Resp {
    json_resp(code, &json!({ "error": m }))
}

/// The JSON body of a state-changing request. The custom header forces a CORS
/// preflight for cross-origin callers; an oversized body is refused, not truncated.
fn mutation<T: serde::de::DeserializeOwned>(req: &mut Request, limit: usize) -> Result<T, Resp> {
    if header(req, "X-Overlord").is_none() {
        return Err(err(403, "missing x-overlord header"));
    }
    let mut body = Vec::new();
    if req.as_reader().take(limit as u64 + 1).read_to_end(&mut body).is_err() || body.len() > limit {
        return Err(err(400, "bad body"));
    }
    serde_json::from_slice(&body).map_err(|_| err(400, "bad json"))
}

pub(super) fn with_mutation<T: serde::de::DeserializeOwned>(
    req: &mut Request,
    limit: usize,
    f: impl FnOnce(T) -> Resp,
) -> Resp {
    match mutation(req, limit) {
        Ok(v) => f(v),
        Err(resp) => resp,
    }
}

pub(super) fn add_cors_headers<R: Read>(resp: &mut Response<R>, origin: &str) {
    for (k, v) in [
        ("Access-Control-Allow-Origin", origin),
        ("Access-Control-Allow-Methods", "GET, POST"),
        (
            "Access-Control-Allow-Headers",
            "content-type, x-overlord, if-none-match",
        ),
        ("Access-Control-Max-Age", "600"),
        ("Vary", "Origin"),
    ] {
        add_header(resp, k, v);
    }
}

/// `OVERLORD_BOARD`: the address of the board page this dashboard belongs to, which the
/// dashboard links back to. Anything but a plain `http(s)` address is no board.
pub(super) fn board(setting: &str) -> Option<String> {
    let plain = |rest: &str| {
        !rest.is_empty()
            && rest
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-._~:/[]".contains(&b))
    };
    let setting = setting.trim();
    let rest = setting
        .strip_prefix("https://")
        .or_else(|| setting.strip_prefix("http://"))?;
    let slash = if setting.ends_with('/') { "" } else { "/" };
    (plain(rest) && !rest.starts_with('/')).then(|| format!("{setting}{slash}"))
}

/// The origin (`scheme://host[:port]`) of a board address, spelled as a browser sends it in
/// `Origin`: lower case, without the port its scheme implies.
pub(super) fn board_origin(board: &str) -> Option<String> {
    let (scheme, rest) = board.split_once("://")?;
    let scheme = scheme.to_ascii_lowercase();
    let authority = rest.split('/').next()?.to_ascii_lowercase();
    let implied = if scheme == "https" { ":443" } else { ":80" };
    let host = authority.strip_suffix(implied).unwrap_or(&authority);
    (!host.is_empty()).then(|| format!("{scheme}://{host}"))
}

pub(super) fn configured_board() -> Option<String> {
    board(&std::env::var("OVERLORD_BOARD").unwrap_or_default())
}

/// `/embed/t/<host>/<pane>`: the one terminal screen a board page may frame.
pub(super) fn is_embed(path: &str) -> bool {
    path.starts_with("/embed/t/")
}

/// `ancestor` is the board's origin for the embedded terminal screen, and `None` everywhere else.
pub(super) fn add_security_headers<R: Read>(resp: &mut Response<R>, immutable: bool, ancestor: Option<&str>) {
    let cc = if immutable {
        "public, max-age=31536000, immutable"
    } else {
        "no-store"
    };
    add_header(resp, "Cache-Control", cc);
    if let Some(board) = ancestor {
        // Only the configured board may frame this screen; it shows one pane and links nowhere else.
        add_header(resp, "Content-Security-Policy", &format!("frame-ancestors {board}"));
    } else {
        // The dashboard types into agents: it must never run inside another site's frame.
        add_header(resp, "X-Frame-Options", "DENY");
        add_header(resp, "Content-Security-Policy", "frame-ancestors 'none'");
    }
}
