//! `overlord daemon`: on-demand file-backed state and HTTP API.

mod assets;
mod ext_api;
mod files_api;
mod http_util;
mod input;
mod peer;
mod push_external;
mod read_only;
mod routes;
mod scan;
mod seen;
mod subproc;
mod tailnet;
mod voice;

#[cfg(test)]
mod tests;
#[cfg(test)]
pub(crate) use tests::observed_task;

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use serde_json::Value;
use tiny_http::Server;

use http_util::origin_of;
use scan::ScanCache;
use seen::{IdleSettle, load_seen};

pub use scan::print_scan;
pub(crate) use subproc::output_within;

pub struct Config {
    pub listen: String,
    pub name: String,
    pub peers: Vec<(String, String)>, // (name, base url)
}

type States = Arc<Mutex<crate::file_state::Tracker>>;

/// Requests are handled by a few workers so that one stalled upload or slow tmux
/// call cannot stop the dashboard's polling and input with it.
const WORKERS: usize = 16;

struct Http {
    cfg: Config,
    states: States,
    /// Short-lived shared scan cache so concurrent multi-device polls reuse one scan.
    scan_cache: Mutex<ScanCache>,
    /// Serializes cache-miss scans so concurrent polls share one scan instead of thundering.
    scan_flight: Mutex<()>,
    /// Last acknowledged stop fingerprint per pane so checking on one device clears all devices.
    seen: Mutex<HashMap<String, String>>,
    /// Debounces brief working -> idle flashes before showing the unseen blue dot.
    idle_settle: Mutex<IdleSettle>,
    /// Serializes `/api/keys` and deduplicates retried request IDs.
    input: Mutex<VecDeque<String>>,
    /// Per-pane pending tmux `Ctrl+B` prefix timestamp.
    prefix: Mutex<HashMap<String, Instant>>,
    quotas: crate::quota::Cache,
    tailnet_cache: Mutex<Option<(Instant, Value)>>,
    allowed_hosts: HashSet<String>,
    allowed_origins: HashSet<String>,
    /// The board page the dashboard links back to, when one is configured.
    board: Option<String>,
    /// The origin of that page: the one site allowed to load the fonts from here.
    board_origin: Option<String>,
    access: peer::Access,
    /// The path segment that every address under `/view/` and `/ext/` carries.
    view_key: String,
}

fn validated_board_overlord_origin(raw: &str) -> Option<String> {
    let (scheme, rest) = raw.split_once("://")?;
    if !scheme.eq_ignore_ascii_case("https")
        || rest.is_empty()
        || rest.contains(['/', '?', '#', '@'])
        || rest.chars().any(char::is_whitespace)
    {
        return None;
    }
    let origin = http_util::board_origin(raw)?;
    let authority = origin.strip_prefix("https://")?;
    if authority.len() > 260 {
        return None;
    }
    let valid = if let Some(rest) = authority.strip_prefix('[') {
        let (name, tail) = rest.split_once(']')?;
        let ipv6: std::net::Ipv6Addr = name.parse().ok()?;
        let segments = ipv6.segments();
        let embedded_v4 = segments[..6] == [0, 0, 0, 0, 0, 0]
            || segments[..6] == [0, 0, 0, 0, 0, 0xffff];
        let port_ok = tail.is_empty()
            || tail.strip_prefix(':').is_some_and(|port| {
                !port.is_empty()
                    && port.bytes().all(|b| b.is_ascii_digit())
                    && port.parse::<u16>().is_ok_and(|port| port != 0)
            });
        port_ok && !ipv6.is_loopback() && !ipv6.is_unspecified() && !embedded_v4
    } else {
        let (name, port) = authority
            .rsplit_once(':')
            .map_or((authority, None), |(name, port)| (name, Some(port)));
        let port_ok = port.is_none_or(|port| {
            !port.is_empty()
                && port.bytes().all(|b| b.is_ascii_digit())
                && port.parse::<u16>().is_ok_and(|port| port != 0)
        });
        let lower = name.to_ascii_lowercase();
        let labels: Vec<&str> = name.split('.').collect();
        let public = lower != "localhost"
            && !lower.ends_with(".localhost")
            && !lower.starts_with("0x")
            && match lower.parse::<std::net::Ipv4Addr>() {
                Ok(address) => !address.is_loopback() && !address.is_unspecified(),
                Err(_) => labels
                    .last()
                    .is_some_and(|label| label.bytes().any(|b| b.is_ascii_alphabetic())),
            };
        let labels_ok = !name.is_empty()
            && name.len() <= 253
            && labels.iter().all(|label| {
                !label.is_empty()
                    && label.len() <= 63
                    && label.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
                    && !label.starts_with('-')
                    && !label.ends_with('-')
            });
        port_ok && public && labels_ok
    };
    valid.then_some(origin)
}

fn build_allowed_sets(cfg: &Config) -> (HashSet<String>, HashSet<String>) {
    let board_overlord_origin = std::env::var("OVERLORD_BOARD_OVERLORD_ORIGIN").ok();
    build_allowed_sets_with(cfg, board_overlord_origin.as_deref())
}

fn build_allowed_sets_with(cfg: &Config, board_overlord_origin: Option<&str>) -> (HashSet<String>, HashSet<String>) {
    let port = cfg.listen.rsplit(':').next().unwrap_or("7377");
    let mut hosts: HashSet<String> = [
        format!("127.0.0.1:{port}"),
        format!("localhost:{port}"),
        format!("[::1]:{port}"),
    ]
    .into();
    let mut origins: HashSet<String> = [
        format!("http://127.0.0.1:{port}"),
        format!("http://localhost:{port}"),
        format!("http://[::1]:{port}"),
    ]
    .into();
    for (_, url) in &cfg.peers {
        if let Some((o, h)) = origin_of(url) {
            let o = o.to_ascii_lowercase();
            let h = h.to_ascii_lowercase();
            // Browsers and tailscale serve may omit default ports (:443 / :80) in Host and Origin.
            if let Some(bare) = o.strip_prefix("https://").and_then(|s| s.strip_suffix(":443")) {
                origins.insert(format!("https://{bare}"));
                hosts.insert(bare.to_string());
            } else if let Some(bare) = o.strip_prefix("http://").and_then(|s| s.strip_suffix(":80")) {
                origins.insert(format!("http://{bare}"));
                hosts.insert(bare.to_string());
            }
            origins.insert(o);
            hosts.insert(h);
        }
    }
    if let Some(origin) = board_overlord_origin.and_then(validated_board_overlord_origin) {
        if let Some((_, host)) = origin_of(&origin) {
            origins.insert(origin);
            hosts.insert(host);
        }
    }
    (hosts, origins)
}

fn build_http(cfg: Config, states: States, bound: std::net::SocketAddr) -> Arc<Http> {
    let (allowed_hosts, allowed_origins) = build_allowed_sets(&cfg);
    let quota_peers = cfg
        .peers
        .iter()
        .filter(|(name, _)| name != &cfg.name)
        .map(|(_, url)| url.clone())
        .collect();
    let board = http_util::configured_board();
    Arc::new(Http {
        access: peer::Access::from_env(bound),
        cfg,
        states,
        scan_cache: Mutex::new(ScanCache::default()),
        scan_flight: Mutex::new(()),
        seen: Mutex::new(load_seen()),
        idle_settle: Mutex::new(IdleSettle::default()),
        input: Mutex::new(VecDeque::new()),
        prefix: Mutex::new(HashMap::new()),
        quotas: crate::quota::start(quota_peers),
        tailnet_cache: Mutex::new(None),
        allowed_hosts,
        allowed_origins,
        board_origin: board.as_deref().and_then(http_util::board_origin),
        board,
        view_key: http_util::new_view_key(),
    })
}

fn raise_nofile_limit() {
    const TARGET: libc::rlim_t = 8192;
    let mut rl = libc::rlimit {
        rlim_cur: 0,
        rlim_max: 0,
    };
    // SAFETY: `rl` is a valid, initialized `libc::rlimit` pointer.
    if unsafe { libc::getrlimit(libc::RLIMIT_NOFILE, &mut rl) } != 0 {
        return;
    }
    let next = TARGET.min(rl.rlim_max);
    if next <= rl.rlim_cur {
        return;
    }
    rl.rlim_cur = next;
    // SAFETY: `rl` is a valid `libc::rlimit` pointer with `rlim_cur <= rlim_max`.
    let _ = unsafe { libc::setrlimit(libc::RLIMIT_NOFILE, &rl) };
}

fn spawn_workers(server: Arc<Server>, http: Arc<Http>) {
    let workers: Vec<_> = (0..WORKERS)
        .filter_map(|n| {
            let (server, http) = (server.clone(), http.clone());
            std::thread::Builder::new()
                .name(format!("http-{n}"))
                .spawn(move || {
                    while let Ok(req) = server.recv() {
                        http.handle(req);
                    }
                    // Exit immediately so long-lived SSE workers never block launchd/systemd restart.
                    eprintln!("overlord: listener closed; exiting for service restart");
                    std::process::exit(1);
                })
                .map_err(|e| eprintln!("overlord: http worker: {e}"))
                .ok()
        })
        .collect();
    for worker in workers {
        let _ = worker.join();
    }
}

pub fn run(cfg: Config) {
    raise_nofile_limit();
    let states: States = Arc::new(Mutex::new(crate::file_state::Tracker::persistent(crate::state_file(
        "transcripts.json",
    ))));
    let server = match Server::http(&cfg.listen) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("overlord: cannot listen on {}: {e}", cfg.listen);
            std::process::exit(1);
        }
    };
    let bound = match peer::bound(&server) {
        Ok(address) => address,
        Err(e) => {
            eprintln!("overlord: cannot listen on {}: {e}", cfg.listen);
            std::process::exit(1);
        }
    };
    crate::viewport::recover();
    crate::metrics::start();
    eprintln!("overlord: {} listening on http://{}", cfg.name, cfg.listen);
    let push_peers: Vec<(String, String)> = cfg
        .peers
        .iter()
        .filter(|(name, _)| name != &cfg.name)
        .cloned()
        .collect();
    let push_self = cfg.name.clone();
    let http = build_http(cfg, states, bound);
    let push_http = Arc::clone(&http);
    crate::push::spawn_watcher(
        push_self,
        push_peers,
        Arc::new(move || push_http.local_session_values()),
    );
    spawn_workers(Arc::new(server), http);
}
