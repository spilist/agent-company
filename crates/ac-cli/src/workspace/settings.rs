//! Machine-local settings: one file per machine, written by `ac workspace init`.

use super::{Result, settings_write};
use std::{
    collections::BTreeMap,
    fs,
    io::{BufRead, Write},
    path::{Path, PathBuf},
};

pub const HELP: &str = "usage: ac workspace init [SETTINGS_FILE] [--check]
       ac workspace init [SETTINGS_FILE] [--machine NAME] [--tailnet SUFFIX]
           [--login LOGIN] [--main NAME] [--store PATH] [--assets PATH]
           [--bind ADDRESS] [--overlord ADDRESS] [--cli NAME] [--account NAME]

init writes one machine's settings file (default ~/.config/agent-company/workspace.env).
It asks only for per-machine values with no default: the tailnet suffix, the
commander's Tailscale login and the workspace host name. CLIS and ACCOUNT are
optional inventory labels. Workers discover local logins automatically. All else
(AC_ORIGIN, ENDPOINT, peer origin, allowed-login line) is derived and stored
beside them, so changing one input changes every derived value. Lines init
does not know keep their text and order in the file, and the file before the
write is copied beside it as FILE.bak for restore. init never changes a real account,
touches another machine, edits systemd units, or installs anything; for
overlord and other machines it prints the apply text.

--check reads the file and prints one line per problem: what is wrong, where it
is written, and the exact fix. It recomputes every derived value from the
inputs and compares the inputs with `tailscale status --json` and the loopback
overlord's peer list when they answer.";

/// One input field: (key in the file, flag, prompt). One row per field.
const FIELDS: &[(&str, &str, &str)] = &[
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
    ("CLIS", "--cli", "Optional CLI inventory"),
    ("ACCOUNT", "--account", "Optional account label"),
];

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

/// Derived values, computed in one place from the inputs.
fn derive(inputs: &BTreeMap<String, String>) -> Vec<(&'static str, String)> {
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
    let page = if tailnet.is_empty() || machine.is_empty() {
        String::new()
    } else {
        format!("https://{machine}.{tailnet}:7377")
    };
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
        ("AC_OVERLORD_PAGE", page.clone()),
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
    out.push(("PEER_ORIGIN", page));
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

/// Read one value with EnvironmentFile quoting, without executing the file.
/// The scanner also consumes other assignments so their multiline values
/// cannot be mistaken for new settings.
pub(super) fn environment_value(text: &str, wanted: &str) -> Option<String> {
    #[derive(Clone, Copy)]
    enum Mode {
        Key,
        Before,
        Bare,
        Single,
        Double,
        BareEscape,
        DoubleEscape,
        Comment,
    }
    fn space(c: char) -> bool {
        matches!(c, ' ' | '\t' | '\r')
    }
    fn commit(key: &str, value: &str, wanted: &str, found: &mut Option<String>) {
        if key.trim_matches(space) == wanted {
            *found = Some(value.to_owned());
        }
    }
    let mut mode = Mode::Key;
    let (mut key, mut value) = (String::new(), String::new());
    let mut trailing = None;
    let mut found = None;
    for c in text.chars() {
        match mode {
            Mode::Key => match c {
                '\n' | '\r' => key.clear(),
                '#' | ';' if key.is_empty() => mode = Mode::Comment,
                '=' if !key.is_empty() => mode = Mode::Before,
                c if key.is_empty() && space(c) => (),
                _ => key.push(c),
            },
            Mode::Before => match c {
                '\n' | '\r' => {
                    commit(&key, &value, wanted, &mut found);
                    key.clear();
                    value.clear();
                    mode = Mode::Key;
                }
                '\'' => mode = Mode::Single,
                '"' => mode = Mode::Double,
                '\\' => {
                    trailing = None;
                    mode = Mode::BareEscape;
                }
                c if space(c) => (),
                _ => {
                    value.push(c);
                    trailing = None;
                    mode = Mode::Bare;
                }
            },
            Mode::Bare => match c {
                '\n' | '\r' => {
                    if let Some(i) = trailing.take() {
                        value.truncate(i);
                    }
                    commit(&key, &value, wanted, &mut found);
                    key.clear();
                    value.clear();
                    mode = Mode::Key;
                }
                '\\' => {
                    trailing = None;
                    mode = Mode::BareEscape;
                }
                _ => {
                    if space(c) {
                        if trailing.is_none() {
                            trailing = Some(value.len());
                        }
                    } else {
                        trailing = None;
                    }
                    value.push(c);
                }
            },
            Mode::Single => {
                if c == '\'' {
                    mode = Mode::Before;
                } else {
                    value.push(c);
                }
            }
            Mode::Double => match c {
                '"' => mode = Mode::Before,
                '\\' => mode = Mode::DoubleEscape,
                _ => value.push(c),
            },
            Mode::BareEscape => {
                if !matches!(c, '\n' | '\r') {
                    value.push(c);
                }
                mode = Mode::Bare;
            }
            Mode::DoubleEscape => {
                if matches!(c, '"' | '\\' | '$' | '`') {
                    value.push(c);
                } else if c != '\n' {
                    value.push('\\');
                    value.push(c);
                }
                mode = Mode::Double;
            }
            Mode::Comment => {
                if matches!(c, '\n' | '\r') {
                    mode = Mode::Key;
                }
            }
        }
    }
    if matches!(
        mode,
        Mode::Before
            | Mode::Bare
            | Mode::Single
            | Mode::Double
            | Mode::BareEscape
            | Mode::DoubleEscape
    ) {
        if matches!(mode, Mode::Bare)
            && let Some(i) = trailing
        {
            value.truncate(i);
        }
        commit(&key, &value, wanted, &mut found);
    }
    found
}

fn read_file(path: &Path) -> Result<BTreeMap<String, String>> {
    if !path.exists() {
        return Ok(BTreeMap::new());
    }
    Ok(parse(&fs::read_to_string(path)?))
}

fn inputs_of(all: &BTreeMap<String, String>) -> BTreeMap<String, String> {
    FIELDS
        .iter()
        .filter_map(|(key, _, _)| all.get(*key).map(|value| (key.to_string(), value.clone())))
        .collect()
}

fn render(all: &BTreeMap<String, String>) -> String {
    let mut out = String::from(
        "# ac machine settings, written by `ac workspace init`; machine-local, never committed.\n",
    );
    for (key, _, _) in FIELDS {
        if let Some(value) = all.get(*key) {
            out.push_str(&format!("{key}={value}\n"));
        }
    }
    out.push_str("# Derived from the values above; stored so the service can read them, recomputed by init --check.\n");
    for (key, _) in derive(&inputs_of(all)) {
        if let Some(value) = all.get(key) {
            out.push_str(&format!("{key}={value}\n"));
        }
    }
    out
}

fn write_file(path: &Path, all: &BTreeMap<String, String>) -> Result<Option<PathBuf>> {
    let mut order: Vec<&str> = FIELDS.iter().map(|(key, _, _)| *key).collect();
    order.extend(derive(&inputs_of(all)).iter().map(|(key, _)| *key));
    let existing = fs::read_to_string(path).unwrap_or_default();
    settings_write::write_file(path, &existing, &order, all, &render(all))
}

fn apply_text(file: &Path, inputs: &BTreeMap<String, String>) -> String {
    let (machine, tailnet, main) = (
        inputs.get("MACHINE").cloned().unwrap_or_default(),
        inputs.get("TAILNET").cloned().unwrap_or_default(),
        inputs.get("MAIN").cloned().unwrap_or_default(),
    );
    let main = if main.is_empty() {
        machine.clone()
    } else {
        main
    };
    let mut out = format!("Settings file: {}\n", file.display());
    for (key, value) in derive(inputs) {
        out.push_str(&format!("{key}={value}\n"));
    }
    if !machine.is_empty() && !tailnet.is_empty() {
        out.push_str(&format!(
            "Overlord on this machine (OVERLORD_ALLOWED_LOGINS is the install input):\n  export OVERLORD_ALLOWED_LOGINS={}\n",
            inputs.get("COMMANDER_LOGIN").cloned().unwrap_or_default()
        ));
        out.push_str(&format!(
            "Peer drop-in text for overlord on {main} (apply by hand; init never edits systemd units):\n  --peer {machine}=https://{machine}.{tailnet}:7377\n"
        ));
    }
    out.push_str(&format!(
        "Other machines reach the workspace at https://{main}.{tailnet}/agent-company. Their worker prompt ENDPOINT line must name it."
    ));
    out
}

struct Flags {
    check: bool,
    values: BTreeMap<String, String>,
}

fn parse_flags(args: &[&str]) -> Result<(Option<PathBuf>, Flags)> {
    let mut file = None;
    let mut flags = Flags {
        check: false,
        values: BTreeMap::new(),
    };
    let mut index = 0;
    while index < args.len() {
        let arg = args[index];
        index += 1;
        if arg == "--check" {
            flags.check = true;
            continue;
        }
        if let Some(key) = FIELDS
            .iter()
            .find(|(_, flag, _)| *flag == arg)
            .map(|(key, _, _)| *key)
        {
            let value = args.get(index).ok_or(format!("{arg} needs a value"))?;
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

fn overlord_peers(address: &str) -> Option<Vec<String>> {
    let agent = ureq::Agent::new_with_defaults();
    let url = format!("{}/api/peers", address.trim_end_matches('/'));
    let response = agent.get(&url).header("X-Overlord", "ac").call().ok()?;
    let value: serde_json::Value = response.into_body().read_json().ok()?;
    let list = value
        .get("peers")
        .or_else(|| value.get("result"))?
        .as_array()?;
    Some(
        list.iter()
            .filter_map(|peer| {
                peer.get("name")
                    .and_then(|name| name.as_str())
                    .map(str::to_owned)
            })
            .collect(),
    )
}
pub(super) fn check(path: &Path) -> usize {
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
        if matches!(*key, "CLIS" | "ACCOUNT") {
            continue;
        }
        if all.get(*key).is_none_or(|value| value.is_empty()) {
            problems.push(format!("MISSING KEY {key} in {}: {prompt}. Fix: run `ac workspace init {}` (or pass {flag}) and restart the service.", path.display(), path.display()));
        }
    }
    let inputs = inputs_of(&all);
    for (key, expected) in derive(&inputs) {
        if let Some(stored) = all.get(key)
            && stored != &expected
        {
            problems.push(format!("MISMATCH {key} in {}: it says {stored:?}, the values above need {expected:?}. Fix: run `ac workspace init {}`.", path.display(), path.display()));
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
        let host = facts
            .pointer("/Self/HostName")
            .and_then(|value| value.as_str())
            .unwrap_or_default();
        if let Some(machine) = inputs.get("MACHINE")
            && !host.is_empty()
            && machine != host
        {
            problems.push(format!("MISMATCH MACHINE in {}: it says {machine:?}, `tailscale status --json` reports this machine as {host:?}. Fix: set MACHINE to {host:?} and run `ac workspace init {}`.", path.display(), path.display()));
        }
    } else {
        problems.push(format!("UNVERIFIED TAILNET and MACHINE against tailscale in {}: `tailscale status --json` did not answer. Fix: join this machine to the tailnet and run `ac workspace init {} --check` again.", path.display(), path.display()));
    }
    problems.extend(crate::workspace::worker::seat_settings::init_problems(&all));
    if let (Some(address), Some(tailnet)) = (inputs.get("OVERLORD"), inputs.get("TAILNET"))
        && let Some(peers) = overlord_peers(address)
        && peers.is_empty()
    {
        problems.push(format!("MISMATCH OVERLORD peer list in {}: overlord at {address} lists no peers. Fix: add each peer with a systemd drop-in (--peer NAME=https://NAME.{tailnet}:7377) and restart the overlord service.", path.display()));
    }
    for problem in &problems {
        println!("{problem}");
    }
    problems.len()
}

pub(super) fn run(args: &[&str]) -> Result<()> {
    if matches!(args, ["--help" | "-h"]) {
        println!("{HELP}");
        return Ok(());
    }
    let (file, flags) = parse_flags(args)?;
    let path = file.clone().unwrap_or_else(default_file);
    if flags.check {
        let problems = check(&path);
        if problems == 0 {
            println!("{}: all settings agree.", path.display());
        } else {
            return Err(format!("{problems} settings problems above").into());
        }
        return Ok(());
    }
    let mut all = read_file(&path)?;
    for (key, value) in &flags.values {
        all.insert(key.clone(), value.clone());
    }
    settings_write::seed_inputs(&mut all);
    let stdin = std::io::stdin();
    let mut reader = stdin.lock();
    for (key, flag, prompt) in FIELDS {
        if matches!(*key, "CLIS" | "ACCOUNT") {
            continue;
        }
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
            derived_after["PEER_ORIGIN"],
            "https://vinc.tailbbb.ts.net:7377"
        );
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
    fn environment_value_matches_quoted_origin_rules_without_evaluation() {
        let cases = [
            ("AC_PERF_ORIGIN=ws-task\n", Some("ws-task")),
            ("AC_PERF_ORIGIN='ws-task'\n", Some("ws-task")),
            ("AC_PERF_ORIGIN=\"ws-task\"\n", Some("ws-task")),
            ("AC_PERF_ORIGIN=\"ws-\"'task'\r\n", Some("ws-task")),
            ("# comment\rAC_PERF_ORIGIN=ws-task\r", Some("ws-task")),
            ("OTHER=x\rAC_PERF_ORIGIN=ws-task\n", Some("ws-task")),
            (
                "AC_PERF_ORIGIN=wrong\rAC_PERF_ORIGIN=ws-task\r",
                Some("ws-task"),
            ),
            ("AC_PERF_ORIGIN=ws-\\\rtask\r", Some("ws-task")),
            ("AC_PERF_ORIGIN=\"ws-\\\r\ntask\"\n", Some("ws-\\\r\ntask")),
            ("AC_PERF_ORIGIN=ws-\"task\"\n", Some("ws-\"task\"")),
            ("AC_PERF_ORIGIN=ws\\-task\n", Some("ws-task")),
            ("AC_PERF_ORIGIN=\"ws-\\\ntask\"\n", Some("ws-task")),
            ("AC_PERF_ORIGIN=ws-\\ task\n", Some("ws- task")),
            ("AC_PERF_ORIGIN=ws-task\\ \n", Some("ws-task ")),
            ("AC_PERF_ORIGIN=\"ws-\\q\"\n", Some("ws-\\q")),
            (
                "AC_PERF_ORIGIN=ws-task #not-a-comment\n",
                Some("ws-task #not-a-comment"),
            ),
            (
                "; AC_PERF_ORIGIN=wrong\n# AC_PERF_ORIGIN=wrong\nAC_PERF_ORIGIN=right\n",
                Some("right"),
            ),
            (
                "OTHER='x\nAC_PERF_ORIGIN=wrong\n'\nAC_PERF_ORIGIN=right\n",
                Some("right"),
            ),
            ("AC_PERF_ORIGIN=right\nAC_PERF_ORIGIN=''\n", Some("")),
            (
                "AC_PERF_ORIGIN=right\nAC_PERF_ORIGIN=wrong\n",
                Some("wrong"),
            ),
            ("AC_PERF_ORIGIN='ws-task", Some("ws-task")),
            ("AC_PERF_ORIGIN=\u{a0}ws-task\n", Some("\u{a0}ws-task")),
            (
                "AC_PERF_ORIGIN=$(touch /tmp/never)\n",
                Some("$(touch /tmp/never)"),
            ),
            ("OTHER=ws-task\n", None),
        ];
        for (text, expected) in cases {
            assert_eq!(
                environment_value(text, "AC_PERF_ORIGIN").as_deref(),
                expected,
                "{text:?}"
            );
        }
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
