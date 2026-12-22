use super::{ApiResult, App};
use crate::workspace::generated::{self, Identity, Source};
use axum::{
    Json,
    extract::State,
    http::{HeaderValue, StatusCode},
};
use serde_json::json;
use std::{
    fs,
    io::ErrorKind,
    net::{IpAddr, SocketAddr, UdpSocket},
    sync::Arc,
};

pub fn same_origin(origin: &str, headers: &axum::http::HeaderMap) -> bool {
    !headers.contains_key("origin")
        || headers.get("origin").and_then(|v| v.to_str().ok()) == Some(origin)
}

pub(super) async fn identity(
    State(app): State<Arc<App>>,
    axum::extract::ConnectInfo(peer): axum::extract::ConnectInfo<SocketAddr>,
    headers: axum::http::HeaderMap,
) -> ApiResult {
    let refused = |status, text: &str| Err((status, Json(json!({"error": text}))));
    let table = fs::read_to_string("/proc/net/tcp");
    let (looked, proxied) = proxy(table, peer, app.address, app.proxy_uid);
    let sent = |name| {
        let values = headers.get_all(name).iter();
        let texts = values.map(|value| value.to_str().ok().map(str::to_owned));
        texts.collect::<Option<Vec<_>>>().unwrap_or_default()
    };
    let site = headers.get("sec-fetch-site").map(HeaderValue::as_bytes);
    match generated::identity(
        looked,
        proxied,
        &app.commander_login,
        &sent("tailscale-user-login"),
        source(&sent("x-forwarded-for"), |ip| {
            UdpSocket::bind((ip, 0)).map(drop)
        }),
        same_origin(&app.origin, &headers),
        site.is_none_or(|site| site == b"same-origin"),
    ) {
        Identity::Nobody => refused(
            StatusCode::NOT_FOUND,
            "No commander identity accompanies this request.",
        ),
        Identity::Foreign => refused(
            StatusCode::FORBIDDEN,
            "The browser origin must match the configured workspace origin.",
        ),
        Identity::Untold => refused(
            StatusCode::SERVICE_UNAVAILABLE,
            "The identity could not be checked; ask again.",
        ),
        Identity::Credential => match crate::workspace::credentials::key(&app.root, None) {
            Ok(credential) => Ok(Json(json!({"credential": credential}))),
            Err(_) => refused(
                StatusCode::INTERNAL_SERVER_ERROR,
                "The commander credential is unavailable.",
            ),
        },
    }
}

pub fn proxy(
    table: std::io::Result<String>,
    peer: SocketAddr,
    server: SocketAddr,
    uid: u32,
) -> (bool, bool) {
    match table {
        Ok(table) => match owner(&table, peer, server) {
            Some(found) => (true, found == uid),
            None => (peer.is_ipv6(), false),
        },
        Err(error) => (error.kind() == ErrorKind::NotFound, false),
    }
}

pub fn source(sent: &[String], bind: impl FnOnce(IpAddr) -> std::io::Result<()>) -> Source {
    let [only] = sent else {
        return Source::Unknown;
    };
    let Ok(ip) = only.parse::<IpAddr>() else {
        return Source::Unknown;
    };
    let tailnet = match ip {
        IpAddr::V4(ip) => ip.octets()[0] == 100 && ip.octets()[1] & 0xC0 == 0x40,
        IpAddr::V6(ip) => ip.segments()[..3] == [0xfd7a, 0x115c, 0xa1e0],
    };
    match bind(ip) {
        Ok(()) => Source::Here,
        Err(error) if tailnet && error.kind() == ErrorKind::AddrNotAvailable => Source::Elsewhere,
        Err(error) if tailnet && error.kind() != ErrorKind::AddrNotAvailable => Source::Untold,
        Err(_) => Source::Unknown,
    }
}

pub fn owner(table: &str, client: SocketAddr, server: SocketAddr) -> Option<u32> {
    let cell = |address: SocketAddr| match address {
        SocketAddr::V4(v4) => Some(format!(
            "{:08X}:{:04X}",
            u32::from_le_bytes(v4.ip().octets()),
            v4.port()
        )),
        SocketAddr::V6(_) => None,
    };
    let (local, remote) = (cell(client)?, cell(server)?);
    let sockets = table.lines().filter_map(|line| {
        let fields: Vec<&str> = line.split_whitespace().collect();
        (fields.len() > 9 && fields[1] == local && fields[2] == remote && fields[9] != "0")
            .then(|| (fields[9], fields[7].parse::<u32>().ok()))
    });
    let mut found = sockets
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter();
    match (found.next(), found.next()) {
        (Some((_, uid)), None) => uid,
        _ => None,
    }
}

pub(super) fn exact(origin: &str) -> bool {
    origin.parse::<axum::http::Uri>().is_ok_and(|uri| {
        uri.authority().is_some()
            && uri.path() == "/"
            && uri.query().is_none()
            && (uri.scheme_str() == Some("https")
                || (uri.scheme_str() == Some("http")
                    && matches!(uri.host(), Some("localhost" | "127.0.0.1" | "[::1]"))))
            && !origin.ends_with('/')
    })
}
