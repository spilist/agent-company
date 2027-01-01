use super::super::duty::generated::hidden;
use std::path::{Path, PathBuf};

pub(super) fn is_terminal_check(command: &[String]) -> bool {
    command.first().is_some_and(|program| {
        Path::new(program)
            .file_name()
            .is_some_and(|name| name == "ac")
    }) && command.get(1).map(String::as_str) == Some("workspace")
        && command.get(2).map(String::as_str) == Some("terminal-check")
}
pub(super) fn command_with_endpoint(command: &[String], endpoint: &str) -> Vec<String> {
    let mut command = command.to_vec();
    if is_terminal_check(&command) {
        if command.get(3).is_some_and(|arg| !arg.starts_with('-')) {
            command[3] = endpoint.to_owned();
        } else {
            command.insert(3, endpoint.to_owned());
        }
    }
    command
}

pub(super) fn has_other_endpoint(command: &[String], endpoint: &str) -> bool {
    is_terminal_check(command)
        && command
            .get(3)
            .is_some_and(|arg| !arg.starts_with('-') && arg != endpoint)
}

pub(super) fn summary(output: &[u8]) -> String {
    String::from_utf8_lossy(output)
        .lines()
        .map(|line| {
            line.replace(char::is_control, " ")
                .replace(hidden, "")
                .trim()
                .to_string()
        })
        .find(|line| !line.is_empty())
        .unwrap_or_default()
        .chars()
        .take(300)
        .collect::<String>()
        .trim()
        .to_string()
}

const TERMINAL_STAGES: &[&str] = &[
    "local session list",
    "local Overlord identity and peers",
    "board frame policy",
    "board Overlord peer roster",
    "terminal embed and frame policy",
    "public terminal embed and frame policy",
    "browser origin and session list",
    "peer roster",
];
const TERMINAL_DETAILS: &[&str] = &[
    "terminal checks exceeded their time budget",
    "no answer",
    "body was not read",
    "no CORS preflight answer",
    "no session answer",
];
fn diagnostic_host(host: &str) -> bool {
    if host.is_empty() || host.len() > 260 {
        return false;
    }
    let mut bracketed = false;
    let (name, port) = if let Some(rest) = host.strip_prefix('[') {
        bracketed = true;
        let Some((name, tail)) = rest.split_once(']') else {
            return false;
        };
        if tail.is_empty() {
            (name, None)
        } else if let Some(port) = tail.strip_prefix(':') {
            (name, Some(port))
        } else {
            return false;
        }
    } else if let Some((name, port)) = host.rsplit_once(':') {
        (name, Some(port))
    } else {
        (host, None)
    };
    if port.is_some_and(|port| port.is_empty() || !port.bytes().all(|b| b.is_ascii_digit())) {
        return false;
    }
    !name.is_empty()
        && name.len() <= 253
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b':'))
        && (bracketed || (!name.starts_with(['.', '-']) && !name.ends_with(['.', '-'])))
        && !name.contains("..")
}

fn terminal_detail(detail: &str) -> bool {
    if TERMINAL_DETAILS.contains(&detail) {
        return true;
    }
    detail
        .strip_prefix("HTTP ")
        .and_then(|rest| rest.split_once(", expected "))
        .is_some_and(|(actual, expected)| {
            !actual.is_empty()
                && !expected.is_empty()
                && actual.bytes().all(|b| b.is_ascii_digit())
                && expected.bytes().all(|b| b.is_ascii_digit())
        })
}
fn endpoint_authority(endpoint: &str) -> Option<&str> {
    endpoint
        .split_once("://")
        .and_then(|(_, rest)| rest.split('/').next())
        .filter(|authority| !authority.is_empty())
}
fn approved_diagnostic_host(command: &[String], host: &str, current_endpoint: &str) -> bool {
    if endpoint_authority(current_endpoint)
        .is_some_and(|authority| authority.eq_ignore_ascii_case(host))
    {
        return true;
    }
    let settings = command
        .windows(2)
        .find(|pair| pair[0] == "--settings")
        .map(|pair| PathBuf::from(&pair[1]))
        .unwrap_or_else(|| {
            let mut path = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
            path.push(".config/agent-company/workspace.env");
            path
        });
    let Ok(text) = std::fs::read_to_string(settings) else {
        return false;
    };
    super::super::settings::environment_value(&text, "AC_TERMINAL_HOSTS").is_some_and(|hosts| {
        hosts
            .split_whitespace()
            .any(|name| name.eq_ignore_ascii_case(host))
    })
}
pub(super) fn approved_terminal_diagnostic(
    command: &[String],
    output: &[u8],
    current_endpoint: &str,
) -> Option<String> {
    if !is_terminal_check(command) {
        return None;
    }
    let line = summary(output);
    if line.is_empty() || line.len() > 200 {
        return None;
    }
    if matches!(
        line.as_str(),
        "terminal settings: could not be read — could not verify"
            | "Overlord hosts.env: could not be read — could not verify"
            | "terminal host probe panicked — could not verify"
    ) {
        return Some(line);
    }
    let (core, reason) = line.rsplit_once(" — ")?;
    if reason != "could not verify" {
        return None;
    }
    let (host, rest) = core.split_once(' ')?;
    if !diagnostic_host(host) || !approved_diagnostic_host(command, host, current_endpoint) {
        return None;
    }
    let valid = match rest.split_once(": ") {
        Some((stage, detail)) => TERMINAL_STAGES.contains(&stage) && terminal_detail(detail),
        None => TERMINAL_STAGES.contains(&rest),
    };
    valid.then_some(line)
}
