use crate::workspace::{Result, settings_write};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

pub(super) const FIELDS: &[(&str, &str, &str)] = &[
    ("MACHINE", "--machine", "This machine's tailnet name"),
    ("TAILNET", "--tailnet", "The tailnet suffix (MagicDNS)"),
    (
        "COMMANDER_LOGIN",
        "--login",
        "The commander's Tailscale login",
    ),
    ("MAIN", "--main", "The workspace host's tailnet name"),
    ("STORE", "--store", "The workspace store directory"),
    ("ASSETS", "--assets", "The workspace assets directory"),
    ("BIND", "--bind", "The workspace loopback bind address"),
    ("OVERLORD", "--overlord", "The local overlord address"),
];

pub(super) const TERMINAL_INPUTS: &[&str] = &["TERMINAL_HOSTS", "BOARD_OVERLORD_PAGE"];

pub(super) fn derive(inputs: &BTreeMap<String, String>) -> Vec<(&'static str, String)> {
    let get = |key: &str| inputs.get(key).cloned().unwrap_or_default();
    let machine = get("MACHINE");
    let tailnet = get("TAILNET");
    let main = {
        let declared = get("MAIN");
        if declared.is_empty() {
            machine.clone()
        } else {
            declared
        }
    };
    let port = {
        let declared = get("OVERLORD_PORT");
        if declared.parse::<u16>().is_ok() {
            declared
        } else {
            "7377".to_owned()
        }
    };
    let page = if tailnet.is_empty() || machine.is_empty() {
        String::new()
    } else {
        format!("https://{machine}.{tailnet}:{port}")
    };
    let board_overlord = {
        let explicit = get("BOARD_OVERLORD_PAGE");
        if get("AC_NO_TERMINALS") == "1" {
            if tailnet.is_empty() || machine.is_empty() {
                String::new()
            } else {
                format!("https://{machine}.{tailnet}:{port}")
            }
        } else if !explicit.is_empty() {
            explicit.trim_end_matches('/').to_owned()
        } else if tailnet.is_empty() || main.is_empty() {
            String::new()
        } else {
            format!("https://{main}.{tailnet}:{port}")
        }
    };
    let terminal_hosts = get("TERMINAL_HOSTS")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let mut out: Vec<(&'static str, String)> = vec![
        (
            "AC_ORIGIN",
            if tailnet.is_empty() || machine.is_empty() {
                String::new()
            } else {
                format!("https://{machine}.{tailnet}")
            },
        ),
        ("AC_COMMANDER_LOGIN", get("COMMANDER_LOGIN")),
        ("AC_OVERLORD_PAGE", page),
        ("AC_BOARD_OVERLORD_PAGE", board_overlord),
        ("AC_TERMINAL_HOSTS", terminal_hosts),
        ("OVERLORD_PORT", port),
        ("AC_STORE", get("STORE")),
        ("AC_ASSETS", get("ASSETS")),
        ("AC_BIND", get("BIND")),
        ("AC_OVERLORD", get("OVERLORD")),
    ];
    out.push((
        "ENDPOINT",
        if tailnet.is_empty() || main.is_empty() {
            String::new()
        } else {
            format!("https://{main}.{tailnet}/agent-company")
        },
    ));
    out
}

pub(super) fn parse(text: &str) -> BTreeMap<String, String> {
    text.lines()
        .filter_map(|line| {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                None
            } else {
                line.split_once('=')
                    .map(|(key, value)| (key.trim().to_owned(), value.trim().to_owned()))
            }
        })
        .collect()
}

pub(super) fn read_file(path: &Path) -> Result<BTreeMap<String, String>> {
    if !path.exists() {
        return Ok(BTreeMap::new());
    }
    Ok(parse(&fs::read_to_string(path)?))
}

pub(super) fn inputs_of(all: &BTreeMap<String, String>) -> BTreeMap<String, String> {
    let mut inputs: BTreeMap<String, String> = FIELDS
        .iter()
        .filter_map(|(key, _, _)| all.get(*key).map(|value| (key.to_string(), value.clone())))
        .collect();
    for key in TERMINAL_INPUTS {
        if let Some(value) = all.get(*key) {
            inputs.insert((*key).to_owned(), value.clone());
        }
    }
    if let Some(value) = all.get("OVERLORD_PORT") {
        inputs.insert("OVERLORD_PORT".to_owned(), value.clone());
    }
    if let Some(value) = all.get("AC_NO_TERMINALS") {
        inputs.insert("AC_NO_TERMINALS".to_owned(), value.clone());
    }
    if inputs.get("TERMINAL_HOSTS").is_none_or(String::is_empty)
        && let Some(value) = all.get("AC_TERMINAL_HOSTS")
    {
        inputs.insert("TERMINAL_HOSTS".to_owned(), value.clone());
    }
    inputs
}

pub(super) fn render_text(all: &BTreeMap<String, String>) -> String {
    let mut out = String::from(
        "# ac machine settings, written by `ac workspace init`; machine-local, never committed.\n",
    );
    for (key, _, _) in FIELDS {
        if let Some(value) = all.get(*key) {
            out.push_str(&format!("{key}={value}\n"));
        }
    }
    for key in TERMINAL_INPUTS {
        if let Some(value) = all.get(*key) {
            out.push_str(&format!("{key}={value}\n"));
        }
    }
    if let Some(value) = all.get("AC_NO_TERMINALS") {
        out.push_str(&format!("AC_NO_TERMINALS={value}\n"));
    }
    out.push_str("# Derived from the values above; stored so the service can read them, recomputed by init --check.\n");
    for (key, _) in derive(&inputs_of(all)) {
        if let Some(value) = all.get(key) {
            out.push_str(&format!("{key}={value}\n"));
        }
    }
    out
}

pub(super) fn write_file(path: &Path, all: &BTreeMap<String, String>) -> Result<Option<PathBuf>> {
    let mut order: Vec<&str> = FIELDS.iter().map(|(key, _, _)| *key).collect();
    order.extend(TERMINAL_INPUTS);
    order.push("AC_NO_TERMINALS");
    order.extend(derive(&inputs_of(all)).iter().map(|(key, _)| *key));
    let existing = fs::read_to_string(path).unwrap_or_default();
    settings_write::write_file(path, &existing, &order, all, &render_text(all))
}
