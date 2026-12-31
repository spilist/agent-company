use super::envfile::environment_value;
use crate::workspace::{Result, settings_write};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

pub(super) fn default_overlord_config() -> PathBuf {
    let home = std::env::var("HOME").unwrap_or_default();
    PathBuf::from(home).join(".config/overlord/hosts.env")
}

pub(super) fn adopt_port(
    all: &mut BTreeMap<String, String>,
    overlord: Option<&Path>,
) -> Result<()> {
    let Some(path) = overlord else {
        return Ok(());
    };
    let existing = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(format!("{}: {error}", path.display()).into()),
    };
    if !all.contains_key("OVERLORD_PORT")
        && let Some(port) = environment_value(&existing, "OVERLORD_PORT")
        && port.parse::<u16>().is_ok()
    {
        all.insert("OVERLORD_PORT".to_owned(), port);
    }
    Ok(())
}

pub(super) fn local_terminal_host(all: &mut BTreeMap<String, String>) {
    if all.get("AC_TERMINAL_HOSTS").is_none_or(String::is_empty) {
        let machine = all.get("MACHINE").cloned().unwrap_or_default();
        all.insert("AC_TERMINAL_HOSTS".to_owned(), machine);
    }
}

pub(super) fn write_overlord_config(
    path: &Path,
    endpoint: &str,
    board_overlord_page: &str,
    hosts: &str,
    port: &str,
    replace: bool,
) -> Result<()> {
    if hosts.trim().is_empty() {
        return Err(
            "--overlord-config needs --terminal-hosts (or an existing AC_TERMINAL_HOSTS)".into(),
        );
    }
    if endpoint.is_empty() {
        return Err(
            "--overlord-config needs a derivable ENDPOINT (set --main and --tailnet)".into(),
        );
    }
    let names = hosts.split_whitespace().collect::<Vec<_>>();
    if names.iter().any(|name| {
        !super::super::terminal_contract::types::valid_host_name(name)
            || names.iter().filter(|other| *other == name).count() != 1
    }) {
        return Err(
            format!("--terminal-hosts must be distinct short host names: {hosts:?}").into(),
        );
    }
    let existing = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(error) => return Err(format!("{}: {error}", path.display()).into()),
    };
    let normalized = |value: &str| value.split_whitespace().collect::<Vec<_>>().join(" ");
    let same_roster = |left: &str, right: &str| {
        let mut left = left.split_whitespace().collect::<Vec<_>>();
        let mut right = right.split_whitespace().collect::<Vec<_>>();
        left.sort_unstable();
        right.sort_unstable();
        left == right
    };
    if !replace
        && let Some(previous) = environment_value(&existing, "OVERLORD_HOSTS")
        && !previous.trim().is_empty()
        && !same_roster(&previous, hosts)
    {
        return Err(format!(
            "{} has OVERLORD_HOSTS={previous:?}, not {hosts:?}. Pass --replace-terminal-hosts to replace the canonical roster.",
            path.display()
        )
        .into());
    }
    let quote = settings_write::shell_quote;
    let board = format!("{}/", endpoint.trim_end_matches('/'));
    let board_overlord_origin =
        super::super::terminal_contract::types::origin_of(board_overlord_page).unwrap_or_default();
    let mut updates = BTreeMap::new();
    updates.insert("OVERLORD_BOARD".to_owned(), quote(&board));
    updates.insert("OVERLORD_HOSTS".to_owned(), quote(&normalized(hosts)));
    updates.insert("OVERLORD_PORT".to_owned(), quote(port));
    updates.insert(
        "OVERLORD_BOARD_OVERLORD_ORIGIN".to_owned(),
        quote(&board_overlord_origin),
    );
    let order = [
        "OVERLORD_BOARD",
        "OVERLORD_HOSTS",
        "OVERLORD_PORT",
        "OVERLORD_BOARD_OVERLORD_ORIGIN",
    ];
    let full = format!(
        "# Overlord settings written by `ac workspace init`; sourced by install.sh.\nOVERLORD_BOARD={}\nOVERLORD_HOSTS={}\nOVERLORD_PORT={}\nOVERLORD_BOARD_OVERLORD_ORIGIN={}\n",
        quote(&board),
        quote(&normalized(hosts)),
        quote(port),
        quote(&board_overlord_origin)
    );
    let text = if existing.trim().is_empty() {
        full
    } else {
        settings_write::merged_text(&existing, &order, &updates)
    };
    settings_write::write(path, &text)?;
    Ok(())
}
