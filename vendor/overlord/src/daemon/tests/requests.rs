//! The rules where requests arrive: the origin check, the route and the headers.

use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex};

use tiny_http::{HTTPVersion, Header, Request, TestRequest};

use super::super::http_util::{board_origin, gzip_text, header, new_view_key};
use super::super::scan::ScanCache;
use super::super::seen::IdleSettle;
use super::super::{Config, Http, peer};

const HOST: &str = "127.0.0.1:7377";
const NULL: (&str, &str) = ("Origin", "null");
const NAVIGATE: (&str, &str) = ("Sec-Fetch-Mode", "navigate");

fn http() -> Http {
    Http {
        cfg: Config {
            listen: HOST.into(),
            name: "test".into(),
            peers: Vec::new(),
        },
        states: Arc::new(Mutex::new(crate::file_state::Tracker::default())),
        scan_cache: Mutex::new(ScanCache::default()),
        scan_flight: Mutex::new(()),
        seen: Mutex::new(HashMap::new()),
        idle_settle: Mutex::new(IdleSettle::default()),
        input: Mutex::new(VecDeque::new()),
        prefix: Mutex::new(HashMap::new()),
        quotas: Arc::new(Mutex::new(serde_json::Value::Null)),
        tailnet_cache: Mutex::new(None),
        allowed_hosts: [HOST.to_string()].into(),
        allowed_origins: [format!("http://{HOST}")].into(),
        access: peer::Access::from_env(HOST.parse().unwrap()),
        board: None,
        board_origin: None,
        view_key: new_view_key(),
    }
}

/// The answer to a GET as it is sent: status line, headers and body.
fn get(http: &Http, path: &str, headers: &[(&str, &str)]) -> String {
    let mut request = TestRequest::new().with_path(path);
    for (name, value) in [("Host", HOST)].iter().chain(headers) {
        request = request.with_header(Header::from_bytes(*name, *value).unwrap());
    }
    let mut request: Request = request.into();
    let origin = header(&request, "Origin").map(str::to_string);
    let allowed = origin.as_deref().filter(|o| http.allowed_origins.contains(*o));
    let refusal = http.check_access(&request, origin.as_deref(), allowed);
    let answer = http.answer(&mut request, refusal, allowed);
    let mut sent = Vec::new();
    answer
        .raw_print(&mut sent, HTTPVersion(1, 1), &[], false, None)
        .unwrap();
    // A font body is not text; equal bytes still compare equal once lossily decoded.
    String::from_utf8_lossy(&sent).into_owned()
}

#[test]
fn read_only_sessions_distinguish_failed_listing_from_empty() {
    // tmux_bin caches OVERLORD_TMUX process-wide. Isolate each command from other tests.
    let Ok(case) = std::env::var("OVERLORD_TEST_LISTING") else {
        let test = "read_only_sessions_distinguish_failed_listing_from_empty";
        for (case, bin) in [
            ("missing", "/dev/null/tmux"),
            ("failed", "/usr/bin/false"),
            ("incomplete", "/bin/echo"),
            ("empty", "/usr/bin/true"),
        ] {
            let output = std::process::Command::new(std::env::current_exe().unwrap())
                .arg(test)
                .env("OVERLORD_TEST_LISTING", case)
                .env("OVERLORD_TMUX", bin)
                .output()
                .unwrap();
            assert!(
                output.status.success() && String::from_utf8_lossy(&output.stdout).contains(test),
                "{case}: {output:?}"
            );
        }
        return;
    };
    let http = http();
    let answer = get(&http, "/api/sessions?read_only=1", &[]);
    if case == "empty" {
        assert!(answer.starts_with("HTTP/1.1 200 "), "{answer}");
        assert!(answer.contains(r#""sessions":[]"#), "{answer}");
    } else {
        assert!(answer.starts_with("HTTP/1.1 503 "), "{answer}");
        assert!(
            answer.ends_with(r#"{"error":"tmux pane list unavailable"}"#),
            "{answer}"
        );
        let dashboard = get(&http, "/api/sessions?watcher=1", &[]);
        assert!(dashboard.starts_with("HTTP/1.1 200 "), "{dashboard}");
    }
}

#[test]
fn access_route_reports_configured_logins() {
    let limited = {
        let mut http = http();
        http.access = peer::Access::from_logins("Alice, bob");
        http
    };
    let allowed = get(&limited, "/api/access?login=alice", &[]);
    assert!(allowed.starts_with("HTTP/1.1 200 "), "{allowed}");
    assert!(allowed.ends_with(r#"{"allowed":true}"#), "{allowed}");
    let refused = get(&limited, "/api/access?login=eve", &[]);
    assert!(refused.starts_with("HTTP/1.1 200 "), "{refused}");
    assert!(refused.ends_with(r#"{"allowed":false}"#), "{refused}");
    let missing = get(&limited, "/api/access", &[]);
    assert!(missing.starts_with("HTTP/1.1 400 "), "{missing}");
    let open = {
        let mut http = http();
        http.access = peer::Access::from_logins("");
        http
    };
    let any = get(&open, "/api/access?login=eve", &[]);
    assert!(any.ends_with(r#"{"allowed":true}"#), "{any}");
}

#[test]
fn only_text_for_a_reader_of_gzip_is_compressed() {
    let http = http();
    let served = |path: &str, accept: &str| {
        let mut request: Request = TestRequest::new()
            .with_path(path)
            .with_header(Header::from_bytes("Accept-Encoding", accept).unwrap())
            .into();
        gzip_text(http.answer(&mut request, None, None), &request)
    };
    let packed = |path, accept| {
        let encoding = |h: &&Header| h.field.equiv("Content-Encoding");
        served(path, accept)
            .headers()
            .iter()
            .find(encoding)
            .map(|h| h.value.to_string())
    };
    assert_eq!(packed("/ext/theme.css", "gzip, br").as_deref(), Some("gzip"));
    assert_eq!(packed("/ext/theme.css", "gzip;q=0, br"), None);
    let varies = |h: &Header| h.field.equiv("Vary") && h.value == "Accept-Encoding";
    assert!(served("/ext/theme.css", "br").headers().iter().any(varies));
    assert_eq!(packed("/icon-512.png", "gzip"), None);
    assert_eq!(packed("/api/nothing", "gzip"), None);
    let mut body = String::new();
    let theme = served("/ext/theme.css", "gzip").into_reader();
    std::io::Read::read_to_string(&mut flate2::read::GzDecoder::new(theme), &mut body).unwrap();
    assert!(body.starts_with(":root"), "{body}");
}

#[test]
fn a_key_is_128_random_bits_in_hex() {
    let (one, other) = (new_view_key(), new_view_key());
    for key in [&one, &other] {
        assert_eq!(key.len(), 32);
        assert!(key.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')), "{key}");
    }
    assert_ne!(one, other);
}

#[test]
fn a_fetch_without_the_key_is_refused() {
    let http = http();
    let file = "/view/0/work/secret.txt";
    for path in [file, "/ext/csv-view/index.html"] {
        let from_sandbox = get(&http, path, &[NULL]);
        assert!(from_sandbox.starts_with("HTTP/1.1 403 "), "{from_sandbox}");
        assert!(from_sandbox.contains("origin not allowed"), "{from_sandbox}");
    }
    // No origin at all: a script, style or image element, or a client that says nothing.
    for mode in [None, Some("no-cors"), Some("cors"), Some("same-origin")] {
        let headers: Vec<_> = mode.iter().map(|mode| ("Sec-Fetch-Mode", *mode)).collect();
        let answer = get(&http, file, &headers);
        assert!(answer.starts_with("HTTP/1.1 404 "), "{mode:?}: {answer}");
        assert!(answer.ends_with(r#"{"error":"not found"}"#), "{mode:?}: {answer}");
    }
    // Even a navigation is not answered to a sandboxed frame that names its origin.
    assert!(get(&http, file, &[NULL, NAVIGATE]).starts_with("HTTP/1.1 403 "));
}

#[test]
fn a_navigation_without_the_key_is_redirected_to_the_keyed_address() {
    let http = http();
    let answer = get(&http, "/view/0/work/index.html?tab=2", &[NAVIGATE]);
    assert!(answer.starts_with("HTTP/1.1 302 "), "{answer}");
    let location = format!("\r\nLocation: /view/{}/0/work/index.html?tab=2\r\n", http.view_key);
    assert!(answer.contains(&location), "{answer}");
    assert!(answer.contains("\r\nReferrer-Policy: no-referrer\r\n"), "{answer}");
    assert!(answer.ends_with("\r\n\r\n"), "no body: {answer}");
}

#[test]
fn a_fetch_with_the_key_reaches_the_preview() {
    let http = http();
    // Neither names a pane or an installed extension, so nothing outside the test is read.
    let view = get(&http, &format!("/view/{}/malformed", http.view_key), &[NULL]);
    assert!(view.starts_with("HTTP/1.1 400 "), "{view}");
    assert!(view.contains("invalid view path"), "{view}");
    let asset = get(&http, &format!("/ext/{}/NOT_AN_ID/main.js", http.view_key), &[NULL]);
    assert!(asset.contains("extension asset not found"), "{asset}");
    let theme = get(&http, "/ext/theme.css", &[NULL]);
    assert!(theme.starts_with("HTTP/1.1 200 "), "{theme}");
    for answer in [&view, &asset, &theme] {
        assert!(answer.contains("\r\nAccess-Control-Allow-Origin: *\r\n"), "{answer}");
        assert!(answer.contains("\r\nReferrer-Policy: no-referrer\r\n"), "{answer}");
    }
}

#[test]
fn the_key_admits_no_other_site_and_scopes_an_extension() {
    let http = http();
    let keyed = format!("/view/{}/malformed", http.view_key);
    let foreign = get(&http, &keyed, &[("Origin", "https://other.example")]);
    assert!(foreign.starts_with("HTTP/1.1 403 "), "{foreign}");
    let own = format!("http://{HOST}/ext/{}/csv-view/", http.view_key);
    let policy = http.ext_csp("csv-view");
    assert!(
        policy.contains(&format!("script-src 'unsafe-inline' {own};")),
        "{policy}"
    );
    assert!(!policy.contains(&format!("http://{HOST}/ext/csv-view/")), "{policy}");
}

const BOARD: &str = "https://board.example/agent-company/";
const BOARD_ORIGIN: (&str, &str) = ("Origin", "https://board.example");
const REGULAR: &str = "/vendor/inconsolata-3.5.1/Regular.woff2";
const BOLD: &str = "/vendor/inconsolata-3.5.1/Bold.woff2";

fn with_board() -> Http {
    Http {
        board: Some(BOARD.into()),
        board_origin: board_origin(BOARD),
        ..http()
    }
}

/// The font files exist only in a real build; a placeholder `web/dist` has none to serve.
fn font_is_built() -> bool {
    super::super::assets::serve_web_asset(REGULAR).is_some()
}

#[test]
fn a_board_origin_is_spelled_as_a_browser_sends_it() {
    for (board, origin) in [
        (BOARD, "https://board.example"),
        ("http://127.0.0.1:8080/agent-company/", "http://127.0.0.1:8080"),
        ("https://Board.Example:443/", "https://board.example"),
        ("http://board.example:80/", "http://board.example"),
        ("https://board.example:8443", "https://board.example:8443"),
    ] {
        assert_eq!(board_origin(board).as_deref(), Some(origin), "{board}");
    }
    assert_eq!(board_origin("board.example"), None);
}

#[test]
fn the_board_reads_the_fonts_and_only_the_fonts() {
    let http = with_board();
    for path in [REGULAR, BOLD] {
        let answer = get(&http, path, &[BOARD_ORIGIN]);
        assert!(!answer.contains("origin not allowed"), "{path}: {answer}");
        assert!(answer.contains("\r\nVary: Origin\r\n"), "{path}: {answer}");
        if font_is_built() {
            assert!(answer.starts_with("HTTP/1.1 200 "), "{path}: {answer}");
            assert!(
                answer.contains("\r\nAccess-Control-Allow-Origin: https://board.example\r\n"),
                "{answer}"
            );
            assert!(!answer.contains("Access-Control-Allow-Origin: *"), "{answer}");
            assert!(!answer.contains("Access-Control-Allow-Methods"), "{answer}");
        }
    }
}

#[test]
fn no_other_origin_or_path_is_opened_to_the_board() {
    let http = with_board();
    for (path, origin) in [
        (REGULAR, "https://other.example"),
        (REGULAR, "https://board.example:8443"),
        (REGULAR, "http://board.example"),
        (REGULAR, "https://board.example.evil.example"),
        (REGULAR, "null"),
        ("/vendor/inconsolata-3.5.1/OFL.txt", "https://board.example"),
        ("/assets/Regular-abc.woff2", "https://board.example"),
        ("/api/sessions", "https://board.example"),
        ("/api/metrics?since=0", "https://board.example"),
        ("/", "https://board.example"),
    ] {
        let answer = get(&http, path, &[("Origin", origin)]);
        assert!(answer.starts_with("HTTP/1.1 403 "), "{path} from {origin}: {answer}");
        assert!(answer.contains("origin not allowed"), "{path} from {origin}: {answer}");
        assert!(
            !answer.contains("Access-Control-Allow-Origin"),
            "{path} from {origin}: {answer}"
        );
    }
    let without = get(&http, REGULAR, &[]);
    assert!(!without.contains("Access-Control-Allow-Origin"), "{without}");
    assert!(without.contains("\r\nVary: Origin\r\n"), "{without}");
}

#[test]
fn without_a_board_no_site_reads_the_fonts() {
    let http = http();
    let answer = get(&http, REGULAR, &[BOARD_ORIGIN]);
    assert!(answer.starts_with("HTTP/1.1 403 "), "{answer}");
    assert!(answer.contains("origin not allowed"), "{answer}");
}

#[test]
fn a_font_alias_serves_the_bytes_of_the_bundled_file() {
    if !font_is_built() {
        return;
    }
    let http = http();
    let body = |answer: &str| answer.split_once("\r\n\r\n").map(|(_, body)| body.to_string());
    let alias = get(&http, REGULAR, &[]);
    assert!(alias.contains("\r\nContent-Type: font/woff2\r\n"), "{alias}");
    assert!(alias.contains("immutable"), "{alias}");
    let hashed = super::super::assets::hashed_font(REGULAR).unwrap().to_string();
    assert_eq!(body(&alias), body(&get(&http, &hashed, &[])));
    assert_ne!(body(&alias), body(&get(&http, BOLD, &[])));
}

const EMBED: &str = "/embed/t/test/3";

#[test]
fn only_the_embedded_terminal_may_be_framed_and_only_by_the_board() {
    let http = with_board();
    let embedded = get(&http, EMBED, &[NAVIGATE]);
    assert!(
        embedded.contains("\r\nContent-Security-Policy: frame-ancestors https://board.example\r\n"),
        "{embedded}"
    );
    assert!(!embedded.contains("X-Frame-Options"), "{embedded}");
    assert!(!embedded.contains("frame-ancestors 'none'"), "{embedded}");
    // The dashboard, its terminal and file pages and the API keep refusing every frame.
    for path in [
        "/",
        "/t/test/3",
        "/f/test?file=/tmp/x",
        "/api/peers",
        "/embed",
        "/embedded/t/test/3",
    ] {
        let answer = get(&http, path, &[NAVIGATE]);
        assert!(answer.contains("\r\nX-Frame-Options: DENY\r\n"), "{path}: {answer}");
        assert!(
            answer.contains("\r\nContent-Security-Policy: frame-ancestors 'none'\r\n"),
            "{path}: {answer}"
        );
        assert!(
            !answer.contains("frame-ancestors https://board.example"),
            "{path}: {answer}"
        );
    }
}

#[test]
fn without_a_board_there_is_no_embedded_terminal() {
    let answer = get(&http(), EMBED, &[NAVIGATE]);
    assert!(answer.starts_with("HTTP/1.1 404 "), "{answer}");
    assert!(answer.contains("\r\nX-Frame-Options: DENY\r\n"), "{answer}");
    assert!(answer.contains("frame-ancestors 'none'"), "{answer}");
}
