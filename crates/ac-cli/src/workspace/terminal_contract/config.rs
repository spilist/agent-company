use super::types::{
    CheckError, ContractResult, Failure, is_loopback_host, normalize_endpoint, origin_of,
    valid_host_name,
};
use crate::workspace::settings::envfile::environment_value;
use std::{collections::BTreeMap, path::Path};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Contract {
    pub endpoint: String,
    pub controller_origin: Option<String>,
    pub commander_login: String,
    pub board_address: String,
    pub board_origin: String,
    pub board_overlord: String,
    pub board_overlord_origin: String,
    pub board_overlord_host: String,
    pub board_connect_url: String,
    pub local_base: String,
    pub local_host: String,
    pub hosts: Vec<String>,
    pub urls: BTreeMap<String, String>,
    pub connect_urls: BTreeMap<String, String>,
}

fn value(text: &str, key: &str) -> Option<String> {
    environment_value(text, key)
        .map(|v| v.trim().to_owned())
        .filter(|v| !v.is_empty())
}

fn required(text: &str, key: &str, stage: &str) -> ContractResult<String> {
    value(text, key)
        .ok_or_else(|| CheckError::new(Failure::Mismatch, format!("{stage}: missing {key}")))
}

fn page(raw: &str, allow_http: bool, what: &str) -> ContractResult<String> {
    let raw = raw.trim().trim_end_matches('/');
    let (scheme, rest) = raw
        .split_once("://")
        .ok_or_else(|| CheckError::new(Failure::Mismatch, format!("{what}: not an HTTP origin")))?;
    if rest.is_empty() || rest.contains(['/', '?', '#', '@']) {
        return Err(CheckError::new(
            Failure::Mismatch,
            format!("{what}: must be one origin without a path"),
        ));
    }
    let host = if let Some(bracketed) = rest.strip_prefix('[') {
        bracketed.split(']').next().unwrap_or_default()
    } else {
        rest.split(':').next().unwrap_or_default()
    };
    let loopback = matches!(host, "localhost" | "127.0.0.1" | "::1");
    if scheme != "https" && !(scheme == "http" && (allow_http || loopback)) {
        return Err(CheckError::new(
            Failure::Mismatch,
            format!("{what}: HTTPS is required"),
        ));
    }
    Ok(format!("{scheme}://{rest}"))
}

fn board_page(raw: &str, allow_http: bool, what: &str) -> ContractResult<String> {
    let raw = raw.trim().trim_end_matches('/');
    let (scheme, rest) = raw
        .split_once("://")
        .ok_or_else(|| CheckError::new(Failure::Mismatch, format!("{what}: not an HTTP origin")))?;
    if rest.is_empty() || rest.contains(['/', '?', '#', '@']) {
        return Err(CheckError::new(
            Failure::Mismatch,
            format!("{what}: must be one origin without a path"),
        ));
    }
    let host = authority_host(rest)
        .ok_or_else(|| CheckError::new(Failure::Mismatch, format!("{what}: has no valid host")))?;
    let loopback = is_loopback_host(&host.to_ascii_lowercase());
    if scheme != "https" && !(scheme == "http" && allow_http) {
        return Err(CheckError::new(
            Failure::Mismatch,
            format!("{what}: HTTPS is required"),
        ));
    }
    if loopback && !allow_http {
        return Err(CheckError::new(
            Failure::Mismatch,
            format!("{what}: must be a public origin, not loopback"),
        ));
    }
    Ok(format!("{scheme}://{rest}"))
}

fn port_of(page: &str) -> Option<String> {
    let authority = page.split("://").nth(1)?;
    let (_, port) = authority.rsplit_once(':')?;
    port.parse::<u16>().ok().map(|p| p.to_string())
}

fn port(text: &str, local_page: &str) -> ContractResult<String> {
    if let Some(port) = value(text, "OVERLORD_PORT") {
        if port.parse::<u16>().is_err() {
            return Err(CheckError::new(
                Failure::Mismatch,
                "OVERLORD_PORT is not a TCP port",
            ));
        }
        return Ok(port);
    }
    Ok(port_of(local_page).unwrap_or_else(|| "7377".into()))
}

fn names(raw: &str, what: &str) -> ContractResult<Vec<String>> {
    let mut names = Vec::new();
    for name in raw.split_whitespace() {
        if !valid_host_name(name) || names.iter().any(|n| n == name) {
            return Err(CheckError::new(
                Failure::Mismatch,
                format!("{what}: invalid or duplicate host"),
            ));
        }
        names.push(name.to_owned());
    }
    if names.is_empty() {
        return Err(CheckError::new(
            Failure::Mismatch,
            format!("{what}: the canonical terminal host list is empty"),
        ));
    }
    Ok(names)
}

fn same_names(left: &[String], right: &[String]) -> bool {
    left.len() == right.len() && left.iter().all(|name| right.contains(name))
}

fn authority_host(authority: &str) -> Option<&str> {
    if let Some(rest) = authority.strip_prefix('[') {
        let end = rest.find(']')?;
        let host = &rest[..end];
        let tail = &rest[end + 1..];
        let valid = tail.is_empty()
            || tail
                .strip_prefix(':')
                .is_some_and(|port| !port.is_empty() && port.bytes().all(|b| b.is_ascii_digit()));
        return (valid && !host.is_empty()).then_some(host);
    }
    match authority.rsplit_once(':') {
        Some((host, port)) => {
            (!host.is_empty() && !port.is_empty() && port.bytes().all(|b| b.is_ascii_digit()))
                .then_some(host)
        }
        None => (!authority.is_empty()).then_some(authority),
    }
}

fn url_host(url: &str) -> Option<String> {
    let (scheme, rest) = url.split_once("://")?;
    if scheme.is_empty() || rest.contains(['?', '#', '@']) {
        return None;
    }
    let authority = rest.split('/').next().filter(|value| !value.is_empty())?;
    authority_host(authority).map(str::to_ascii_lowercase)
}

pub(super) fn server_origins(settings: &str) -> Result<Option<String>, String> {
    let origin = environment_value(settings, "AC_ORIGIN");
    super::types::server_origins(
        origin.as_deref(),
        &environment_value(settings, "AC_OVERLORD_PAGE").unwrap_or_default(),
        &environment_value(settings, "AC_BOARD_OVERLORD_PAGE").unwrap_or_default(),
    )?;
    Ok(origin)
}

pub(super) fn enabled(settings: &str, overlord: &str) -> bool {
    if value(settings, "AC_NO_TERMINALS").as_deref() != Some("1") {
        return true;
    }
    let overlord_has_settings = overlord
        .lines()
        .map(str::trim)
        .any(|line| !line.is_empty() && !line.starts_with('#'));
    if overlord_has_settings
        && [
            "OVERLORD_HOSTS",
            "OVERLORD_BOARD",
            "OVERLORD_BOARD_OVERLORD_ORIGIN",
            "OVERLORD_PORT",
        ]
        .iter()
        .any(|key| value(overlord, key).is_none())
    {
        return true;
    }
    let local = value(settings, "MACHINE")
        .map(|name| name.to_ascii_lowercase())
        .unwrap_or_default();
    let tailnet = value(settings, "TAILNET")
        .map(|name| name.to_ascii_lowercase())
        .unwrap_or_default();
    let local_fqdn =
        (!local.is_empty() && !tailnet.is_empty()).then(|| format!("{local}.{tailnet}"));
    let local_authority = |host: &str| {
        is_loopback_host(host)
            || (!local.is_empty() && host == local)
            || local_fqdn.as_deref() == Some(host)
    };
    let remote_hosts = value(overlord, "OVERLORD_HOSTS").is_some_and(|hosts| {
        hosts.split_whitespace().any(|host| {
            !valid_host_name(host) || local.is_empty() || !host.eq_ignore_ascii_case(&local)
        })
    });
    let remote_board = ["OVERLORD_BOARD", "OVERLORD_BOARD_OVERLORD_ORIGIN"]
        .iter()
        .any(|key| {
            value(overlord, key)
                .is_some_and(|url| url_host(&url).is_none_or(|host| !local_authority(&host)))
        });
    let remote_settings = [
        "AC_OVERLORD",
        "OVERLORD",
        "AC_OVERLORD_PAGE",
        "BOARD_OVERLORD_PAGE",
        "AC_BOARD_OVERLORD_PAGE",
    ]
    .iter()
    .any(|key| {
        value(settings, key)
            .is_some_and(|url| url_host(&url).is_none_or(|host| !local_authority(&host)))
    }) || value(settings, "AC_TERMINAL_HOSTS").is_some_and(|hosts| {
        hosts.split_whitespace().any(|host| {
            !valid_host_name(host) || local.is_empty() || !host.eq_ignore_ascii_case(&local)
        })
    });
    remote_hosts || remote_board || remote_settings
}

pub(super) fn load(
    endpoint_arg: &str,
    settings: &str,
    overlord: &str,
    allow_http: bool,
    peer_map: &BTreeMap<String, String>,
) -> ContractResult<Contract> {
    if value(settings, "AC_NO_TERMINALS").as_deref() == Some("1") {
        return Err(CheckError::new(
            Failure::Mismatch,
            "terminal settings have AC_NO_TERMINALS=1 but terminal settings or Overlord still have remote board, origin or host authority; rerun `ac workspace init --no-terminals --overlord-config FILE --replace-terminal-hosts`",
        ));
    }
    let controller_origin = if allow_http {
        None
    } else {
        server_origins(settings).map_err(|why| CheckError::new(Failure::Mismatch, why))?
    };
    let endpoint = normalize_endpoint(endpoint_arg, allow_http, "current ENDPOINT")?;
    let stored_endpoint = normalize_endpoint(
        &required(settings, "ENDPOINT", "terminal settings")?,
        allow_http,
        "settings ENDPOINT",
    )?;
    if endpoint != stored_endpoint {
        return Err(CheckError::new(
            Failure::Mismatch,
            "current ENDPOINT differs from stored ENDPOINT".to_owned(),
        ));
    }
    let board_origin = origin_of(&endpoint).ok_or_else(|| {
        CheckError::new(Failure::Mismatch, "current ENDPOINT has no browser origin")
    })?;
    let board_address = format!("{}/", endpoint.trim_end_matches('/'));
    let board_setting = required(overlord, "OVERLORD_BOARD", "Overlord hosts.env")?;
    let board_setting = format!("{}/", board_setting.trim().trim_end_matches('/'));
    if board_setting != board_address {
        return Err(CheckError::new(
            Failure::Mismatch,
            "Overlord hosts.env: OVERLORD_BOARD does not match current board".to_owned(),
        ));
    }

    let local_host = required(settings, "MACHINE", "terminal settings")?;
    if !valid_host_name(&local_host) {
        return Err(CheckError::new(
            Failure::Mismatch,
            "terminal settings: invalid MACHINE",
        ));
    }
    let tailnet = required(settings, "TAILNET", "terminal settings")?;
    let local_page = page(
        &required(settings, "AC_OVERLORD_PAGE", "terminal settings")?,
        allow_http,
        "AC_OVERLORD_PAGE",
    )?;
    let port = port(settings, &local_page)?;
    let listed = required(overlord, "OVERLORD_PORT", "Overlord hosts.env")?;
    if listed != port {
        return Err(CheckError::new(
            Failure::Mismatch,
            "Overlord hosts.env: OVERLORD_PORT does not match settings port".to_owned(),
        ));
    }
    let expected_local_page = format!("https://{local_host}.{tailnet}:{port}");
    if local_page != expected_local_page && !local_page.starts_with("http://127.0.0.1:") {
        return Err(CheckError::new(
            Failure::Mismatch,
            "AC_OVERLORD_PAGE does not match the derived local page".to_owned(),
        ));
    }
    let local_base = required(settings, "AC_OVERLORD", "terminal settings")?;
    let local_base = page(&local_base, allow_http, "AC_OVERLORD")?;
    if url_host(&local_base).is_none_or(|host| !is_loopback_host(&host)) {
        return Err(CheckError::new(
            Failure::Mismatch,
            "AC_OVERLORD must name the loopback Overlord daemon",
        ));
    }

    let board_overlord = board_page(
        &required(settings, "AC_BOARD_OVERLORD_PAGE", "terminal settings")?,
        allow_http,
        "AC_BOARD_OVERLORD_PAGE",
    )?;
    let board_overlord_origin = origin_of(&board_overlord).ok_or_else(|| {
        CheckError::new(
            Failure::Mismatch,
            "AC_BOARD_OVERLORD_PAGE has no browser origin",
        )
    })?;
    let configured_board_overlord_origin = required(
        overlord,
        "OVERLORD_BOARD_OVERLORD_ORIGIN",
        "Overlord hosts.env",
    )?;
    if configured_board_overlord_origin.trim_end_matches('/') != board_overlord_origin {
        return Err(CheckError::new(
            Failure::Mismatch,
            "Overlord hosts.env: OVERLORD_BOARD_OVERLORD_ORIGIN does not match AC_BOARD_OVERLORD_PAGE origin".to_owned(),
        ));
    }
    let main = required(settings, "MAIN", "terminal settings")?;
    if !valid_host_name(&main) {
        return Err(CheckError::new(
            Failure::Mismatch,
            "terminal settings: invalid MAIN",
        ));
    }
    let explicit_board = value(settings, "BOARD_OVERLORD_PAGE");
    let expected_board = match explicit_board.as_deref() {
        Some(explicit) => board_page(explicit.trim(), allow_http, "BOARD_OVERLORD_PAGE")?,
        None => format!("https://{main}.{tailnet}:{port}"),
    };
    if board_overlord != expected_board {
        return Err(CheckError::new(
            Failure::Mismatch,
            "AC_BOARD_OVERLORD_PAGE does not match the canonical board Overlord page".to_owned(),
        ));
    }
    let board_overlord_host = main;

    let hosts = names(
        &required(settings, "AC_TERMINAL_HOSTS", "terminal settings")?,
        "AC_TERMINAL_HOSTS",
    )?;
    if !hosts.iter().any(|host| host == &board_overlord_host) {
        return Err(CheckError::new(
            Failure::Mismatch,
            format!("AC_TERMINAL_HOSTS does not contain board Overlord host {board_overlord_host}"),
        ));
    }
    if !hosts.iter().any(|host| host == &local_host) {
        return Err(CheckError::new(
            Failure::Mismatch,
            format!("AC_TERMINAL_HOSTS does not contain local host {local_host}"),
        ));
    }
    if let Some(inputs) = value(settings, "TERMINAL_HOSTS") {
        let inputs = names(&inputs, "TERMINAL_HOSTS")?;
        if inputs != hosts {
            return Err(CheckError::new(
                Failure::Mismatch,
                "TERMINAL_HOSTS and AC_TERMINAL_HOSTS differ",
            ));
        }
    }
    let listed = names(
        &required(overlord, "OVERLORD_HOSTS", "Overlord hosts.env")?,
        "OVERLORD_HOSTS",
    )?;
    if !same_names(&hosts, &listed) {
        return Err(CheckError::new(
            Failure::Mismatch,
            "Overlord hosts.env: OVERLORD_HOSTS differs from canonical AC_TERMINAL_HOSTS"
                .to_owned(),
        ));
    }
    let commander_login = required(settings, "COMMANDER_LOGIN", "terminal settings")?;

    let mut urls = BTreeMap::new();
    let mut connect_urls = BTreeMap::new();
    for host in &hosts {
        let canonical = format!("https://{host}.{tailnet}:{port}");
        let connected = if let Some(mapped) = peer_map.get(host) {
            page(mapped, allow_http, "--peer-map")?
        } else {
            canonical.clone()
        };
        urls.insert(host.clone(), canonical);
        connect_urls.insert(host.clone(), connected);
    }
    if let Some(extra) = peer_map.keys().find(|host| !hosts.contains(host)) {
        return Err(CheckError::new(
            Failure::Mismatch,
            format!("--peer-map names host {extra} outside AC_TERMINAL_HOSTS"),
        ));
    }
    let board_connect_url =
        if explicit_board.is_some() && !peer_map.contains_key(&board_overlord_host) {
            board_overlord.clone()
        } else {
            connect_urls[&board_overlord_host].clone()
        };

    Ok(Contract {
        endpoint,
        controller_origin,
        commander_login,
        board_address,
        board_origin,
        board_overlord,
        board_overlord_origin,
        board_overlord_host,
        board_connect_url,
        local_base,
        local_host,
        hosts,
        urls,
        connect_urls,
    })
}

pub(super) fn read_optional(path: &Path) -> ContractResult<String> {
    match std::fs::read_to_string(path) {
        Ok(text) => Ok(text),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        Err(_) => Err(CheckError::new(
            Failure::Unknown,
            "Overlord hosts.env: could not be read".to_owned(),
        )),
    }
}

pub(super) fn read_required(path: &Path) -> ContractResult<String> {
    match std::fs::read_to_string(path) {
        Ok(text) => Ok(text),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Err(CheckError::new(
            Failure::Mismatch,
            "terminal settings: file is missing".to_owned(),
        )),
        Err(_) => Err(CheckError::new(
            Failure::Unknown,
            "terminal settings: could not be read".to_owned(),
        )),
    }
}

#[cfg(test)]
#[path = "config_tests.rs"]
mod tests;
