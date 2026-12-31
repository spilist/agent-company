use std::{collections::BTreeMap, path::PathBuf};

pub(crate) const HELP: &str = "usage: ac workspace terminal-check ENDPOINT [--settings FILE] [--overlord-config FILE] [--allow-http] [--peer-map HOST=URL]...

Checks the commander-facing board and the complete canonical terminal route without
writing to a pane. ENDPOINT is the current invocation's board endpoint; a differing
local settings ENDPOINT fails instead of certifying an old board. Only GET and
OPTIONS are sent. Exit 0 means the whole route agrees, 1 a configuration or response
mismatch, 2 a communication or read failure.";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Failure {
    Unknown,
    Mismatch,
}

impl Failure {
    pub(crate) fn code(self) -> i32 {
        match self {
            Self::Mismatch => 1,
            Self::Unknown => 2,
        }
    }

    pub(crate) fn reason(self) -> &'static str {
        match self {
            Self::Mismatch => "configuration or response mismatch",
            Self::Unknown => "could not verify",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CheckError {
    pub failure: Failure,
    pub stage: String,
}

impl CheckError {
    pub(crate) fn new(failure: Failure, stage: impl Into<String>) -> Self {
        Self {
            failure,
            stage: stage.into(),
        }
    }
}

impl std::fmt::Display for CheckError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{} — {}", self.stage, self.failure.reason())
    }
}

impl std::error::Error for CheckError {}

pub(crate) type ContractResult<T> = std::result::Result<T, CheckError>;

#[derive(Clone, Debug)]
pub(crate) struct Options {
    pub endpoint: String,
    pub settings: PathBuf,
    pub overlord_config: PathBuf,
    pub allow_http: bool,
    pub peer_map: BTreeMap<String, String>,
}

pub(crate) fn default_file(parts: &[&str]) -> PathBuf {
    let mut path = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
    for part in parts {
        path.push(part);
    }
    path
}

pub(crate) fn options(args: &[&str]) -> Result<Options, String> {
    let Some((&endpoint, rest)) = args.split_first() else {
        return Err(HELP.into());
    };
    if matches!(endpoint, "--help" | "-h") {
        return Err(HELP.into());
    }
    let mut parsed = Options {
        endpoint: endpoint.to_owned(),
        settings: default_file(&[".config", "agent-company", "workspace.env"]),
        overlord_config: default_file(&[".config", "overlord", "hosts.env"]),
        allow_http: false,
        peer_map: BTreeMap::new(),
    };
    let mut index = 0;
    while index < rest.len() {
        let flag = rest[index];
        index += 1;
        match flag {
            "--allow-http" => parsed.allow_http = true,
            "--settings" | "--overlord-config" | "--peer-map" => {
                let value = rest
                    .get(index)
                    .ok_or_else(|| format!("{flag} needs a value"))?;
                index += 1;
                match flag {
                    "--settings" => parsed.settings = PathBuf::from(value),
                    "--overlord-config" => parsed.overlord_config = PathBuf::from(value),
                    _ => {
                        let (host, url) =
                            value.split_once('=').ok_or(" --peer-map needs HOST=URL")?;
                        if !valid_host_name(host) || url.is_empty() {
                            return Err("--peer-map needs a canonical HOST=URL".into());
                        }
                        parsed.peer_map.insert(host.to_owned(), url.to_owned());
                    }
                }
            }
            _ => {
                return Err(format!(
                    "Unknown flag {flag}; see ac workspace terminal-check --help"
                ));
            }
        }
    }
    Ok(parsed)
}

pub(crate) fn valid_host_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 63
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
        && name
            .as_bytes()
            .first()
            .is_some_and(u8::is_ascii_alphanumeric)
        && name
            .as_bytes()
            .last()
            .is_some_and(u8::is_ascii_alphanumeric)
}

fn exact_origin(origin: &str) -> bool {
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

pub(in crate::workspace) fn server_origins(
    origin: Option<&str>,
    local: &str,
    board: &str,
) -> Result<(), String> {
    for (name, origin) in [
        ("Origin", origin),
        ("AC_OVERLORD_PAGE", Some(local)),
        ("AC_BOARD_OVERLORD_PAGE", Some(board)),
    ] {
        let Some(origin) = origin else { continue };
        if !(exact_origin(origin) || (name != "Origin" && origin.is_empty())) {
            return Err(format!(
                "{name} must be an exact HTTPS origin or loopback HTTP origin, without a trailing slash or path"
            ));
        }
        if name == "AC_BOARD_OVERLORD_PAGE"
            && !origin.is_empty()
            && !origin.parse::<axum::http::Uri>().ok().is_some_and(|uri| {
                uri.scheme_str() == Some("https")
                    && uri.host().is_some_and(|host| !is_loopback_host(host))
            })
        {
            return Err(
                "AC_BOARD_OVERLORD_PAGE must be a public HTTPS origin for the embedded dashboard"
                    .into(),
            );
        }
    }
    Ok(())
}

pub(crate) fn is_loopback_host(host: &str) -> bool {
    let host = host
        .trim()
        .trim_matches(['[', ']'])
        .trim_end_matches('.')
        .to_ascii_lowercase();
    if host.is_empty() {
        return true;
    }
    if host == "localhost" || host.ends_with(".localhost") {
        return true;
    }
    if let Ok(address) = host.parse::<std::net::Ipv4Addr>() {
        return address.is_loopback() || address.is_unspecified();
    }
    if let Ok(address) = host.parse::<std::net::Ipv6Addr>() {
        let segments = address.segments();
        let embedded_v4 =
            segments[..6] == [0, 0, 0, 0, 0, 0] || segments[..6] == [0, 0, 0, 0, 0, 0xffff];
        return address.is_loopback() || address.is_unspecified() || embedded_v4;
    }
    let labels: Vec<&str> = host.split('.').collect();
    host.starts_with("0x")
        || labels
            .iter()
            .all(|label| !label.is_empty() && label.bytes().all(|b| b.is_ascii_digit()))
}

fn loopback_authority(authority: &str) -> bool {
    let host = if let Some(rest) = authority.strip_prefix('[') {
        rest.split(']').next().unwrap_or_default()
    } else {
        authority.split(':').next().unwrap_or_default()
    };
    matches!(host, "localhost" | "127.0.0.1" | "::1")
}

pub(crate) fn normalize_endpoint(
    raw: &str,
    allow_http: bool,
    what: &str,
) -> ContractResult<String> {
    let raw = raw.trim();
    let (scheme, rest) = raw
        .split_once("://")
        .ok_or_else(|| CheckError::new(Failure::Mismatch, format!("{what}: not an HTTP URL")))?;
    let authority = rest.split('/').next().unwrap_or_default();
    if authority.is_empty()
        || rest.contains(['?', '#', '@'])
        || (scheme != "https"
            && !(scheme == "http" && (allow_http || loopback_authority(authority))))
    {
        return Err(CheckError::new(
            Failure::Mismatch,
            format!("{what}: must be an HTTPS URL or an allowed loopback HTTP URL"),
        ));
    }
    Ok(format!("{scheme}://{}", rest.trim_end_matches('/')))
}

pub(crate) fn origin_of(url: &str) -> Option<String> {
    let (scheme, rest) = url.split_once("://")?;
    let scheme = scheme.to_ascii_lowercase();
    let authority = rest.split('/').next()?.to_ascii_lowercase();
    let implied = if scheme == "https" { ":443" } else { ":80" };
    let host = authority.strip_suffix(implied).unwrap_or(&authority);
    (!host.is_empty()).then(|| format!("{scheme}://{host}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn origins_use_browser_default_port_spelling() {
        assert_eq!(
            origin_of("https://Main.Tail.test:443/agent-company").as_deref(),
            Some("https://main.tail.test")
        );
        assert_eq!(
            origin_of("https://main.tail.test:8443/agent-company").as_deref(),
            Some("https://main.tail.test:8443")
        );
    }

    #[test]
    fn endpoints_are_current_http_urls_without_query_or_credentials() {
        assert_eq!(
            normalize_endpoint("https://main.tail.test/agent-company", false, "test").unwrap(),
            "https://main.tail.test/agent-company"
        );
        assert_eq!(
            normalize_endpoint("http://127.0.0.1:4817/agent-company", false, "test").unwrap(),
            "http://127.0.0.1:4817/agent-company"
        );
        for invalid in [
            "https://main.tail.test/agent-company?old=1",
            "ftp://main.tail.test/agent-company",
            "http://main.tail.test/agent-company",
        ] {
            assert!(
                normalize_endpoint(invalid, false, "test").is_err(),
                "{invalid}"
            );
        }
        assert!(normalize_endpoint("http://main.tail.test/agent-company", true, "test").is_ok());
    }

    #[test]
    fn canonical_host_names_are_single_dns_labels() {
        assert!(valid_host_name("alpha"));
        assert!(valid_host_name("host-two"));
        assert!(!valid_host_name("alpha mac"));
        assert!(!valid_host_name("-alpha"));
        assert!(!valid_host_name("alpha.tail.test"));
        assert!(!valid_host_name("$(touch x)"));
    }
}
