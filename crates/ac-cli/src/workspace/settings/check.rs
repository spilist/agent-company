use super::super::terminal_contract::{
    terminals_enabled,
    types::{is_loopback_host, valid_host_name},
};
use super::envfile::environment_value;
use super::shared::{FIELDS, derive, inputs_of, read_file};
use std::{collections::BTreeMap, fs, path::Path};

pub(crate) fn check(path: &Path, overlord_config: &Path) -> usize {
    let mut problems: Vec<String> = Vec::new();
    if !path.exists() {
        println!(
            "MISSING FILE {}: it does not exist. Fix: run `ac workspace init {}` and answer for the per-machine values, then restart the service.",
            path.display(),
            path.display()
        );
        return 1;
    }
    let mut all = match read_file(path) {
        Ok(all) => all,
        Err(error) => {
            println!(
                "UNREADABLE FILE {}: {error}. Fix: make the file readable or run `ac workspace init {}`.",
                path.display(),
                path.display()
            );
            return 1;
        }
    };
    if all.get("STORE").is_none_or(|value| value.is_empty())
        && let Some(store) = all.get("AC_STORE").cloned()
    {
        all.insert("STORE".to_owned(), store);
    }
    for (key, flag, prompt) in FIELDS {
        if all.get(*key).is_none_or(|value| value.is_empty()) {
            problems.push(format!("MISSING KEY {key} in {}: {prompt}. Fix: run `ac workspace init {}` (or pass {flag}) and restart the service.", path.display(), path.display()));
        }
    }
    let inputs = inputs_of(&all);
    let derived: BTreeMap<&str, String> = derive(&inputs).into_iter().collect();
    for (key, expected) in derive(&inputs) {
        if let Some(stored) = all.get(key)
            && stored != &expected
        {
            problems.push(format!("MISMATCH {key} in {}: it says {stored:?}, the values above need {expected:?}. Fix: run `ac workspace init {}`.", path.display(), path.display()));
        }
    }
    let flat = all
        .iter()
        .map(|(key, value)| format!("{key}={value}\n"))
        .collect::<String>();
    let overlord_text = match fs::read_to_string(overlord_config) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(error) => {
            problems.push(format!(
                "UNREADABLE OVERLORD CONFIG {}: {error}. Fix: make it readable before checking or installing.",
                overlord_config.display()
            ));
            String::new()
        }
    };
    if terminals_enabled(&flat, &overlord_text) {
        if all.get("AC_NO_TERMINALS").map(String::as_str) == Some("1") {
            problems.push(format!(
                "REMOTE TERMINAL AUTHORITY with AC_NO_TERMINALS=1 in {}: Overlord still has a remote board, origin or host. Fix: run `ac workspace init {} --no-terminals --overlord-config {} --replace-terminal-hosts`.",
                path.display(),
                path.display(),
                overlord_config.display()
            ));
        }
        for key in [
            "AC_OVERLORD_PAGE",
            "AC_BOARD_OVERLORD_PAGE",
            "AC_TERMINAL_HOSTS",
            "AC_OVERLORD",
            "ENDPOINT",
        ] {
            if all.get(key).is_none_or(|value| value.is_empty()) {
                problems.push(format!("MISSING KEY {key} in {}: the terminal contract is enabled. Fix: run `ac workspace init {} --terminal-hosts \"NAME...\" --overlord-config {}`.", path.display(), path.display(), overlord_config.display()));
            }
        }
        let hosts = all.get("AC_TERMINAL_HOSTS").cloned().unwrap_or_default();
        let names = hosts.split_whitespace().collect::<Vec<_>>();
        let valid = !names.is_empty()
            && names.iter().all(|name| {
                valid_host_name(name) && names.iter().filter(|other| *other == name).count() == 1
            });
        if !valid {
            problems.push(format!(
                "INVALID AC_TERMINAL_HOSTS in {}: {hosts:?} must be distinct short host names.",
                path.display()
            ));
        }
        let endpoint = derived.get("ENDPOINT").cloned().unwrap_or_default();
        let expected_board = format!("{}/", endpoint.trim_end_matches('/'));
        let expected_hosts = names.join(" ");
        match environment_value(&overlord_text, "OVERLORD_BOARD") {
            Some(board) if !endpoint.is_empty() && format!("{}/", board.trim().trim_end_matches('/')) == expected_board => {}
            Some(board) => problems.push(format!(
                "MISMATCH OVERLORD_BOARD in {}: it says {board:?}, the current ENDPOINT needs {expected_board:?}. Fix: run `ac workspace init {} --overlord-config {}`.",
                overlord_config.display(), path.display(), overlord_config.display()
            )),
            None => problems.push(format!(
                "MISSING OVERLORD_BOARD in {}: the Overlord installer has no board. Fix: run `ac workspace init {} --overlord-config {}`.",
                overlord_config.display(), path.display(), overlord_config.display()
            )),
        }
        match environment_value(&overlord_text, "OVERLORD_HOSTS") {
            Some(listed) => {
                let mut actual = listed.split_whitespace().collect::<Vec<_>>();
                let mut expected = names.clone();
                actual.sort_unstable();
                expected.sort_unstable();
                if actual != expected {
                    problems.push(format!(
                        "MISMATCH OVERLORD_HOSTS in {}: it says {listed:?}, AC_TERMINAL_HOSTS needs {expected_hosts:?}. Fix: run `ac workspace init {} --overlord-config {} --replace-terminal-hosts`.",
                        overlord_config.display(),
                        path.display(),
                        overlord_config.display()
                    ));
                }
            }
            None => problems.push(format!(
                "MISSING OVERLORD_HOSTS in {}: the Overlord installer has no canonical roster. Fix: run `ac workspace init {} --overlord-config {}`.",
                overlord_config.display(), path.display(), overlord_config.display()
            )),
        }
        let machine = inputs.get("MACHINE").cloned().unwrap_or_default();
        let main = inputs
            .get("MAIN")
            .filter(|value| !value.is_empty())
            .cloned()
            .unwrap_or_else(|| machine.clone());
        let port = inputs
            .get("OVERLORD_PORT")
            .cloned()
            .unwrap_or_else(|| "7377".into());
        let tailnet = inputs.get("TAILNET").cloned().unwrap_or_default();
        let explicit_page = inputs
            .get("BOARD_OVERLORD_PAGE")
            .filter(|value| !value.is_empty())
            .cloned();
        let expected_board_page = explicit_page
            .clone()
            .unwrap_or_else(|| format!("https://{main}.{tailnet}:{port}"));
        let page_shape_ok = expected_board_page
            .split_once("://")
            .is_some_and(|(scheme, rest)| {
                let host = if let Some(bracketed) = rest.strip_prefix('[') {
                    bracketed.split(']').next().unwrap_or_default()
                } else {
                    rest.split(':').next().unwrap_or_default()
                };
                scheme == "https"
                    && !rest.is_empty()
                    && !rest.contains(['/', '?', '#', '@'])
                    && !is_loopback_host(host)
            });
        if !page_shape_ok {
            problems.push(format!(
                "INVALID BOARD_OVERLORD_PAGE in {}: {expected_board_page:?} must be one public HTTPS origin without a path. Fix: run `ac workspace init {} --board-overlord-page ORIGIN`.",
                path.display(),
                path.display()
            ));
        }
        let expected_origin =
            super::super::terminal_contract::types::origin_of(&expected_board_page)
                .unwrap_or_default();
        match environment_value(&overlord_text, "OVERLORD_PORT") {
            Some(listed) if listed.trim() == port => {}
            Some(listed) => problems.push(format!(
                "MISMATCH OVERLORD_PORT in {}: it says {listed:?}, settings need {port:?}. Fix: run `ac workspace init {} --overlord-config {} --overlord-port {port}`.",
                overlord_config.display(), path.display(), overlord_config.display()
            )),
            None => problems.push(format!(
                "MISSING OVERLORD_PORT in {}: the Overlord installer has no canonical port. Fix: run `ac workspace init {} --overlord-config {}`.",
                overlord_config.display(), path.display(), overlord_config.display()
            )),
        }
        match environment_value(&overlord_text, "OVERLORD_BOARD_OVERLORD_ORIGIN") {
            Some(origin) if !expected_origin.is_empty() && origin.trim_end_matches('/') == expected_origin => {}
            Some(origin) => problems.push(format!(
                "MISMATCH OVERLORD_BOARD_OVERLORD_ORIGIN in {}: it says {origin:?}, the canonical board Overlord page {expected_board_page:?} needs {expected_origin:?}. Fix: run `ac workspace init {} --overlord-config {}`.",
                overlord_config.display(), path.display(), overlord_config.display()
            )),
            None => problems.push(format!(
                "MISSING OVERLORD_BOARD_OVERLORD_ORIGIN in {}: Overlord cannot allow the board Overlord page's browser origin. Fix: run `ac workspace init {} --overlord-config {}`.",
                overlord_config.display(), path.display(), overlord_config.display()
            )),
        }
        if !names.contains(&main.as_str()) {
            problems.push(format!(
                "INVALID AC_TERMINAL_HOSTS in {}: it must contain the board Overlord host {main:?}. Fix: run `ac workspace init {} --terminal-hosts {:?} --overlord-config {} --replace-terminal-hosts`.",
                path.display(),
                path.display(),
                names.join(" "),
                overlord_config.display()
            ));
        }
        if !names.contains(&machine.as_str()) {
            problems.push(format!(
                "INVALID AC_TERMINAL_HOSTS in {}: it must contain this machine's host {machine:?}. Fix: run `ac workspace init {} --terminal-hosts {:?} --overlord-config {} --replace-terminal-hosts`.",
                path.display(),
                path.display(),
                names.join(" "),
                overlord_config.display()
            ));
        }
        if let Some(address) = inputs.get("OVERLORD") {
            let loopback = address.split_once("://").is_some_and(|(scheme, rest)| {
                let authority = rest.split('/').next().unwrap_or_default();
                let host = if let Some(bracketed) = authority.strip_prefix('[') {
                    bracketed.split(']').next().unwrap_or_default()
                } else {
                    authority.split(':').next().unwrap_or_default()
                };
                matches!(scheme, "https" | "http")
                    && matches!(host, "localhost" | "127.0.0.1" | "::1")
            });
            if !loopback {
                problems.push(format!(
                    "INVALID OVERLORD in {}: it says {address:?}, but terminal checks require the loopback Overlord daemon. Fix: set OVERLORD in {} to http://127.0.0.1:7378 and run `ac workspace init {}`.",
                    path.display(),
                    path.display(),
                    path.display()
                ));
            }
            let expected: BTreeMap<String, String> = names
                .iter()
                .filter(|name| **name != machine)
                .map(|name| {
                    (
                        (*name).to_owned(),
                        format!("https://{name}.{tailnet}:{port}"),
                    )
                })
                .collect();
            match super::super::delivery::overlord::roster(address.trim_end_matches('/')) {
                Ok(roster)
                    if roster.incomplete || roster.local != machine || roster.peers != expected =>
                {
                    problems.push(format!(
                        "MISMATCH OVERLORD peer list in {}: overlord at {address} answers self {:?} and peers {:?}, but the canonical contract needs self {machine:?} and peers {:?}. Fix: run `ac workspace init {} --terminal-hosts {:?} --overlord-config {} --replace-terminal-hosts`, apply the same canonical roster to every host's service, and restart Overlord.",
                        path.display(),
                        roster.local,
                        roster.peers,
                        expected,
                        path.display(),
                        names.join(" "),
                        overlord_config.display()
                    ));
                }
                Ok(_) => {}
                Err(error) => problems.push(format!(
                    "UNVERIFIED OVERLORD peer list in {}: overlord at {address} did not answer: {error}. Fix: start or repair the local Overlord service and rerun `ac workspace init {} --check`.",
                    path.display(),
                    path.display()
                )),
            }
        }
    }
    if let Some(facts) = tailscale_fact() {
        let suffix = facts
            .get("MagicDNSSuffix")
            .and_then(|value| value.as_str())
            .unwrap_or_default();
        if let Some(tailnet) = inputs.get("TAILNET")
            && !suffix.is_empty()
            && tailnet != suffix
        {
            problems.push(format!("MISMATCH TAILNET in {}: it says {tailnet:?}, `tailscale status --json` reports {suffix:?}. Fix: set TAILNET to {suffix:?} and run `ac workspace init {}`.", path.display(), path.display()));
        }
        let dns_name = facts
            .pointer("/Self/DNSName")
            .and_then(|value| value.as_str())
            .unwrap_or_default();
        let host = dns_name
            .split('.')
            .next()
            .filter(|name| !name.is_empty())
            .or_else(|| {
                facts
                    .pointer("/Self/HostName")
                    .and_then(|value| value.as_str())
                    .filter(|name| !name.is_empty())
            })
            .unwrap_or_default();
        if let Some(machine) = inputs.get("MACHINE")
            && !host.is_empty()
            && machine != host
        {
            problems.push(format!("MISMATCH MACHINE in {}: it says {machine:?}, `tailscale status --json` reports this machine as {host:?} (the first DNSName label). Fix: set MACHINE to {host:?} and run `ac workspace init {}`.", path.display(), path.display()));
        }
    } else {
        problems.push(format!("UNVERIFIED TAILNET and MACHINE against tailscale in {}: `tailscale status --json` did not answer. Fix: join this machine to the tailnet and run `ac workspace init {} --check` again.", path.display(), path.display()));
    }
    for problem in &problems {
        println!("{problem}");
    }
    problems.len()
}

fn tailscale_fact() -> Option<serde_json::Value> {
    let output = std::process::Command::new("tailscale")
        .args(["status", "--json"])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    serde_json::from_slice(&output.stdout).ok()
}
