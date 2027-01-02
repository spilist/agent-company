//! Machine-local settings: one file per machine, written by `ac workspace init`.

use super::{Result, settings_write};
use std::{
    collections::BTreeMap,
    fs,
    io::{BufRead, Write},
    path::PathBuf,
};

pub const HELP: &str = "usage: ac workspace init [SETTINGS_FILE] [--check]
       ac workspace init [SETTINGS_FILE] [--machine NAME] [--tailnet SUFFIX]
           [--login LOGIN] [--main NAME] [--store PATH] [--assets PATH]
           [--bind ADDRESS] [--overlord ADDRESS]
           [--terminal-hosts NAMES] [--overlord-port PORT]
           [--board-overlord-page ORIGIN] [--overlord-config FILE]
           [--replace-terminal-hosts] [--no-terminals]

init writes one machine's settings file (default ~/.config/agent-company/workspace.env).
It asks only for per-machine values with no default: the tailnet suffix, the
commander's Tailscale login and the workspace host name. Workers discover local
logins automatically. All else (AC_ORIGIN, ENDPOINT, allowed-login line) is
derived and stored beside them, so changing one input changes every derived
value. Lines init does not know keep their text and order in the file, and the
file before the write is copied beside it as FILE.bak for restore. init never
changes a real account, touches another machine, edits systemd units, or installs
anything; for overlord and other machines it prints the apply text.
For --bind use 127.0.0.1:PORT or [::1]:PORT so the local CLI can connect.

--terminal-hosts is the one explicit canonical terminal roster. With
--overlord-config FILE, init writes shell-quoted OVERLORD_BOARD and
OVERLORD_HOSTS (and OVERLORD_PORT) into that existing Overlord hosts.env,
preserving every other line. Replacing a different host list requires
--replace-terminal-hosts. --no-terminals records an explicit loopback-only
install, clears any previous canonical terminal roster, and with
--overlord-config writes only the local machine's Overlord service settings
without enabling terminal checks. Replace a previous remote roster explicitly
with --replace-terminal-hosts. Re-enable terminals with --terminal-hosts and
--overlord-config; add --replace-terminal-hosts when replacing the loopback-only
roster. That clears AC_NO_TERMINALS. The write/restart/check order is init,
Overlord installer, then `ac workspace terminal-check` and
`ac workspace terminal-smoke`.

--check reads the file and prints one line per problem: what is wrong, where it
is written, and the exact fix. It recomputes every derived value from the
inputs and compares the inputs with `tailscale status --json` and the loopback
overlord's peer list when they answer. An Overlord-enabled file must have the
canonical terminal keys unless AC_NO_TERMINALS=1.";

fn default_file() -> PathBuf {
    let home = std::env::var("HOME").unwrap_or_default();
    PathBuf::from(home).join(".config/agent-company/workspace.env")
}

fn default_for(key: &str) -> Option<String> {
    match key {
        "MACHINE" => std::env::var("HOSTNAME")
            .ok()
            .filter(|name| !name.is_empty()),
        "STORE" => std::env::var("HOME")
            .ok()
            .map(|home| format!("{home}/.local/share/agent-company")),
        "ASSETS" => std::env::var("HOME")
            .ok()
            .map(|home| format!("{home}/.local/share/agent-company/runtime/current")),
        "BIND" => Some("127.0.0.1:4817".to_owned()),
        "OVERLORD" => Some("http://127.0.0.1:7378".to_owned()),
        _ => None,
    }
}

mod check;
pub(crate) mod envfile;
mod render;
mod shared;
mod terminal_file;
pub(super) use check::check;
pub(super) use envfile::environment_value;
use render::apply_text;
#[cfg(test)]
use shared::parse;
use shared::{FIELDS, derive, inputs_of, read_file, write_file};
use terminal_file::{
    adopt_port, default_overlord_config, local_terminal_host, write_overlord_config,
};

struct Flags {
    check: bool,
    values: BTreeMap<String, String>,
    overlord_config: Option<PathBuf>,
    replace_terminal_hosts: bool,
    no_terminals: bool,
}

fn terminal_flag(arg: &str) -> Option<&'static str> {
    match arg {
        "--terminal-hosts" => Some("TERMINAL_HOSTS"),
        "--overlord-port" => Some("OVERLORD_PORT"),
        "--board-overlord-page" => Some("BOARD_OVERLORD_PAGE"),
        _ => None,
    }
}

fn parse_flags(args: &[&str]) -> Result<(Option<PathBuf>, Flags)> {
    let mut file = None;
    let mut flags = Flags {
        check: false,
        values: BTreeMap::new(),
        overlord_config: None,
        replace_terminal_hosts: false,
        no_terminals: false,
    };
    let mut index = 0;
    while index < args.len() {
        let arg = args[index];
        index += 1;
        if arg == "--check" {
            flags.check = true;
            continue;
        }
        if arg == "--replace-terminal-hosts" {
            flags.replace_terminal_hosts = true;
            continue;
        }
        if arg == "--no-terminals" {
            flags.no_terminals = true;
            continue;
        }
        if arg == "--overlord-config" {
            let value = args.get(index).ok_or("--overlord-config needs a value")?;
            flags.overlord_config = Some(PathBuf::from(value));
            index += 1;
            continue;
        }
        if let Some(key) = FIELDS
            .iter()
            .find(|(_, flag, _)| *flag == arg)
            .map(|(key, _, _)| *key)
            .or_else(|| terminal_flag(arg))
        {
            let value = args.get(index).ok_or(format!("{arg} needs a value"))?;
            if key == "OVERLORD_PORT" && value.parse::<u16>().is_err() {
                return Err("--overlord-port needs a TCP port".into());
            }
            flags.values.insert(key.to_owned(), value.to_string());
            index += 1;
            continue;
        }
        if arg.starts_with("--") {
            return Err(format!("Unknown flag {arg}; see ac workspace init --help").into());
        }
        if file.is_some() {
            return Err("Only one settings file may be named".into());
        }
        file = Some(PathBuf::from(arg));
    }
    Ok((file, flags))
}

pub(super) fn run(args: &[&str]) -> Result<()> {
    if matches!(args, ["--help" | "-h"]) {
        println!("{HELP}");
        return Ok(());
    }
    let (file, flags) = parse_flags(args)?;
    let path = file.clone().unwrap_or_else(default_file);
    if flags.check {
        let overlord = flags
            .overlord_config
            .clone()
            .unwrap_or_else(default_overlord_config);
        let problems = check(&path, &overlord);
        if problems == 0 {
            println!("{}: all settings agree.", path.display());
        } else {
            return Err(format!("{problems} settings problems above").into());
        }
        return Ok(());
    }
    let mut all = read_file(&path)?;
    for (key, value) in &flags.values {
        let value = if key == "BOARD_OVERLORD_PAGE" {
            value.trim().trim_end_matches('/').to_owned()
        } else {
            value.clone()
        };
        all.insert(key.clone(), value);
    }
    adopt_port(&mut all, flags.overlord_config.as_deref())?;
    let enables_terminals = ["TERMINAL_HOSTS", "BOARD_OVERLORD_PAGE"]
        .iter()
        .any(|key| flags.values.contains_key(*key));
    let existing_loopback = all.get("AC_NO_TERMINALS").map(String::as_str) == Some("1");
    let loopback = flags.no_terminals || (existing_loopback && !enables_terminals);
    if flags.no_terminals && enables_terminals {
        return Err(
            "--no-terminals cannot be combined with --terminal-hosts or --board-overlord-page"
                .into(),
        );
    }
    if loopback {
        all.insert("AC_NO_TERMINALS".to_owned(), "1".to_owned());
        all.insert("TERMINAL_HOSTS".to_owned(), String::new());
        all.insert("AC_TERMINAL_HOSTS".to_owned(), String::new());
        all.insert("BOARD_OVERLORD_PAGE".to_owned(), String::new());
    } else if enables_terminals {
        all.insert("AC_NO_TERMINALS".to_owned(), "0".to_owned());
    }
    settings_write::seed_inputs(&mut all);
    let stdin = std::io::stdin();
    let mut reader = stdin.lock();
    for (key, flag, prompt) in FIELDS {
        if all.get(*key).is_some_and(|value| !value.is_empty()) {
            continue;
        }
        if let Some(value) = default_for(key) {
            all.insert((*key).to_owned(), value);
            continue;
        }
        eprint!("{prompt} [{key}]: ");
        std::io::stderr().flush()?;
        let mut line = String::new();
        reader.read_line(&mut line)?;
        let line = line.trim();
        if line.is_empty() {
            return Err(format!("{key} is required; rerun with {flag} ...").into());
        }
        all.insert((*key).to_owned(), line.to_owned());
    }
    let inputs = inputs_of(&all);
    for (key, value) in derive(&inputs) {
        all.insert(key.to_owned(), value);
    }
    if !loopback {
        let hosts = all.get("AC_TERMINAL_HOSTS").cloned().unwrap_or_default();
        let names: Vec<&str> = hosts.split_whitespace().collect();
        if names.is_empty() {
            return Err(
                "terminal-enabled init needs --terminal-hosts \"NAME...\" or --no-terminals".into(),
            );
        }
        if names.iter().any(|name| {
            !super::terminal_contract::types::valid_host_name(name)
                || names.iter().filter(|other| *other == name).count() != 1
        }) {
            return Err(
                format!("--terminal-hosts must be distinct short host names: {hosts:?}").into(),
            );
        }
        let machine = all.get("MACHINE").cloned().unwrap_or_default();
        let main = all
            .get("MAIN")
            .filter(|value| !value.is_empty())
            .cloned()
            .unwrap_or_else(|| machine.clone());
        if !names.contains(&machine.as_str()) || !names.contains(&main.as_str()) {
            return Err(format!(
                "AC_TERMINAL_HOSTS must include this machine {machine} and MAIN {main}; pass --terminal-hosts with every registered host."
            )
            .into());
        }
    }
    if loopback {
        let machine = all.get("MACHINE").cloned().unwrap_or_default();
        let tailnet = all.get("TAILNET").cloned().unwrap_or_default();
        let port = all
            .get("OVERLORD_PORT")
            .cloned()
            .unwrap_or_else(|| "7377".into());
        let local_page = if machine.is_empty() || tailnet.is_empty() {
            String::new()
        } else {
            format!("https://{machine}.{tailnet}:{port}")
        };
        all.insert("AC_BOARD_OVERLORD_PAGE".to_owned(), local_page);
        if flags.overlord_config.is_some() {
            local_terminal_host(&mut all);
        }
    }
    if loopback && flags.no_terminals && flags.overlord_config.is_none() {
        let default = default_overlord_config();
        let flat: String = all
            .iter()
            .map(|(key, value)| format!("{key}={value}\n"))
            .collect();
        let remote = match fs::read_to_string(&default) {
            Ok(text) => super::terminal_contract::terminals_enabled(&flat, &text),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => false,
            Err(error) => return Err(format!("{}: {error}", default.display()).into()),
        };
        if remote {
            return Err(format!(
                "{} still lists remote Overlord hosts or remote board/origin authority. Rerun with --overlord-config {} --replace-terminal-hosts so loopback-only conversion removes their authority.",
                default.display(),
                default.display()
            )
            .into());
        }
    }
    if let Some(overlord) = &flags.overlord_config {
        let canonical = |key: &str| all.get(key).map(String::as_str).unwrap_or_default();
        let (board, board_overlord_page) = if loopback {
            let machine = all.get("MACHINE").cloned().unwrap_or_default();
            let tailnet = all.get("TAILNET").cloned().unwrap_or_default();
            let port = all
                .get("OVERLORD_PORT")
                .cloned()
                .unwrap_or_else(|| "7377".into());
            if machine.is_empty() || tailnet.is_empty() {
                (
                    canonical("ENDPOINT").to_owned(),
                    canonical("AC_OVERLORD_PAGE").to_owned(),
                )
            } else {
                (
                    format!("https://{machine}.{tailnet}/agent-company"),
                    format!("https://{machine}.{tailnet}:{port}"),
                )
            }
        } else {
            (
                canonical("ENDPOINT").to_owned(),
                canonical("AC_BOARD_OVERLORD_PAGE").to_owned(),
            )
        };
        write_overlord_config(
            overlord,
            &board,
            &board_overlord_page,
            canonical("AC_TERMINAL_HOSTS"),
            all.get("OVERLORD_PORT")
                .map(String::as_str)
                .unwrap_or("7377"),
            flags.replace_terminal_hosts,
        )?;
        println!("Overlord settings: {}", overlord.display());
    }
    if let Some(backup) = write_file(&path, &all)? {
        println!(
            "Backup: {} (restore: cp {} {})",
            backup.display(),
            backup.display(),
            path.display()
        );
    }
    println!("{}", apply_text(&path, &inputs));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn inputs(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
        pairs
            .iter()
            .map(|(key, value)| (key.to_string(), value.to_string()))
            .collect()
    }

    #[test]
    fn changing_tailnet_changes_every_derived_value() {
        let before = inputs(&[
            ("MACHINE", "vinc"),
            ("TAILNET", "tailaaa.ts.net"),
            ("MAIN", "main"),
            ("COMMANDER_LOGIN", "a@x"),
        ]);
        let after = inputs(&[
            ("MACHINE", "vinc"),
            ("TAILNET", "tailbbb.ts.net"),
            ("MAIN", "main"),
            ("COMMANDER_LOGIN", "a@x"),
        ]);
        let derived_before: BTreeMap<&str, String> = derive(&before).into_iter().collect();
        let derived_after: BTreeMap<&str, String> = derive(&after).into_iter().collect();
        assert_eq!(
            derived_before["ENDPOINT"],
            "https://main.tailaaa.ts.net/agent-company"
        );
        assert_eq!(
            derived_after["ENDPOINT"],
            "https://main.tailbbb.ts.net/agent-company"
        );
        assert_eq!(derived_after["AC_ORIGIN"], "https://vinc.tailbbb.ts.net");
        assert_eq!(
            derived_before["AC_COMMANDER_LOGIN"],
            derived_after["AC_COMMANDER_LOGIN"]
        );
    }

    #[test]
    fn endpoint_follows_main_host() {
        let values = inputs(&[
            ("MACHINE", "vinc"),
            ("TAILNET", "tailbbb.ts.net"),
            ("MAIN", "main"),
        ]);
        let derived: BTreeMap<&str, String> = derive(&values).into_iter().collect();
        assert_eq!(
            derived["ENDPOINT"],
            "https://main.tailbbb.ts.net/agent-company"
        );
    }

    #[test]
    fn parse_skips_comments_and_blank_lines() {
        let parsed = parse("# heading\n\nMACHINE=vinc\nTAILNET=tailbbb.ts.net\n");
        assert_eq!(parsed.get("MACHINE").unwrap(), "vinc");
        assert_eq!(parsed.len(), 2);
    }

    #[test]
    fn check_names_a_missing_key_and_a_stale_derived_value() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("workspace.env");
        fs::write(
            &path,
            "MACHINE=vinc\nTAILNET=tailaaa.ts.net\nMAIN=main\nAC_ORIGIN=https://stale.example\n",
        )
        .unwrap();
        let all = read_file(&path).unwrap();
        let missing = FIELDS
            .iter()
            .filter(|(key, _, _)| all.get(*key).is_none_or(|v| v.is_empty()))
            .count();
        assert!(missing >= 1, "missing keys must be counted");
        let derived: BTreeMap<&str, String> = derive(&inputs_of(&all)).into_iter().collect();
        assert_eq!(derived["AC_ORIGIN"], "https://vinc.tailaaa.ts.net");
        assert_ne!(all.get("AC_ORIGIN").unwrap(), &derived["AC_ORIGIN"]);
    }
}
