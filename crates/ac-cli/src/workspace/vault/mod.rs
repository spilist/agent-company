//! Local operator CLI and the worker start's key reader. No workspace route ever receives a value or a key.
mod hidden;
mod sealed;
use super::Result;
use serde_json::json;
use std::{
    collections::BTreeMap,
    io::{self, IsTerminal, Read, Write},
    path::Path,
    process::{Command, Stdio},
};

const LIMIT: usize = 1024 * 1024;
const WORKER_KEY_SLUG: &str = "ac";
const WORKER_KEY_DESTINATION_PREFIX: &str = "worker-";

pub fn worker_provider_key(home: &Path, agent: &str, variable: &str) -> Option<String> {
    let destination = format!("{WORKER_KEY_DESTINATION_PREFIX}{agent}");
    let document = sealed::Vault::open_for_reading(home, WORKER_KEY_SLUG, &destination)
        .and_then(|vault| vault.read())
        .ok()?;
    let value = settings(&document).ok()?.get(variable)?.one_line?;
    Some(value.to_owned())
}

pub fn optional_setting(
    home: &Path,
    slug: &str,
    destination: &str,
    name: &str,
) -> Result<Option<String>> {
    let keys = home.join(".config/agent-company/vault");
    let data = home.join(".local/share/ac-vault");
    if !keys.is_dir() || !data.is_dir() {
        return Ok(None);
    }
    let document = match sealed::Vault::open_for_reading(home, slug, destination)
        .and_then(|vault| vault.read())
    {
        Ok(document) => document,
        Err(error)
            if error
                .downcast_ref::<std::io::Error>()
                .is_some_and(|io| io.kind() == std::io::ErrorKind::NotFound) =>
        {
            return Ok(None);
        }
        Err(error) => return Err(error),
    };
    let values = settings(&document)?;
    let Some(setting) = values.get(name) else {
        return Ok(None);
    };
    if !setting.ready {
        return Err(format!("Vault setting {name} is empty").into());
    }
    setting
        .one_line
        .map(|value| Some(value.to_owned()))
        .ok_or_else(|| format!("Vault setting {name} must be a single-line value").into())
}
const HELP: &str = "usage: ac vault import|verify|list|rotate|delete SLUG DESTINATION
       ac vault set SLUG DESTINATION NAME [NAME ...]
       ac vault project SLUG DESTINATION REQUEST_KEY HOST EXECUTOR
       ac vault project SLUG DESTINATION REQUEST_KEY --from-show < SHOW.json
       ac vault deliver SLUG DESTINATION -- PROGRAM [ARG ...]

import reads a complete UTF-8 .env from redirected stdin (1 MiB, 128 unique
NAME=value assignments, optional export and quoted values). No expansion.
Each of up to 256 scopes gets a fresh key on replacement. Use a completed
source file or a transport that detects truncation before forwarding input.
set asks for each NAME on the terminal with echo and interrupt keys off, so it
works the same under any shell and leaves the value out of arguments, the
screen and shell history. Names already in the scope keep their values; the
new values replace only the named ones. The sealed scope changes only after
every value was read, and each name is then read back as a worker would
read it. Without a terminal it takes one line per NAME from stdin. An empty
line, EOF or Ctrl-C changes nothing. Only names and readiness are printed.
verify reads stdin and returns 0 for identical bytes or 1 for a mismatch.
list, import and rotate report only names and whether values are nonempty.
project prints a release_target request for workspace apply. Save it for
identical retries. Use HOST EXECUTOR for a new target. For updates supply
workspace show on stdin. Previously declared names absent from the vault
remain required and missing. Nothing is sent or deployed by project.
rotate changes the encryption key. Replace upstream values via import.
delete removes this destination and its local keys. Backups are unaffected.
deliver sends exact bytes to a trusted deployment receiver on stdin. Its
output is discarded. The caller authorizes that program to read all values
in this scope. Run only under a dedicated trusted account. Never supply
values as arguments. Errors exit 2.

Destinations of ac that begin with worker- hold the provider key of a
worker CLI profile, named worker- and that CLI. A worker start on this
machine reads the one variable its profile names, from a single line holding
a bare value of plain characters or a plainly quoted one without a backslash. project refuses
these destinations. They are not release targets.

Key files live under ~/.config/agent-company/vault and ciphertext under
~/.local/share/ac-vault. Keep both private and back them up
separately. Processes running as this user have access to both.";

pub fn run(args: &[String]) -> Result<bool> {
    if args == ["--help"] || args == ["-h"] {
        println!("{HELP}");
        return Ok(true);
    }
    let [op, slug, destination, rest @ ..] = args else {
        return Err(HELP.into());
    };
    validate_target(slug, destination)?;
    let bytes = match (op.as_str(), rest) {
        ("set", names @ [_, ..]) => return set(slug, destination, names),
        ("import", []) => {
            let input = input()?;
            names(&input)?;
            sealed::Vault::open(slug, destination, true)?.replace(Some(&input))?
        }
        ("verify", []) => {
            let candidate = input()?;
            let bytes = sealed::Vault::open(slug, destination, false)?.read()?;
            return Ok(crate::storage::digest(&candidate) == crate::storage::digest(&bytes));
        }
        ("project", _)
            if slug == WORKER_KEY_SLUG
                && destination.starts_with(WORKER_KEY_DESTINATION_PREFIX) =>
        {
            return Err(
                "Destinations of ac that begin with worker- hold worker CLI provider keys and are not release targets"
                    .into(),
            );
        }
        ("project", [key, args @ ..]) => {
            let command = project(slug, destination, key, args)?;
            writeln!(
                io::stdout().lock(),
                "{}",
                json!({"key":key,"command":command})
            )?;
            return Ok(true);
        }
        ("list", []) => sealed::Vault::open(slug, destination, false)?.read()?,
        ("rotate", []) => sealed::Vault::open(slug, destination, false)?.replace(None)?,
        ("delete", []) => {
            sealed::Vault::open(slug, destination, false)?.delete()?;
            return Ok(true);
        }
        ("deliver", [sep, program, args @ ..]) if sep == "--" => {
            let bytes = sealed::Vault::open(slug, destination, false)?.read()?;
            let mut child = Command::new(program)
                .args(args)
                .stdin(Stdio::piped())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()?;
            let sent = child.stdin.take().unwrap().write_all(&bytes);
            if !child.wait()?.success() || sent.is_err() {
                return Err("Deployment receiver failed".into());
            }
            return Ok(true);
        }
        _ => return Err(HELP.into()),
    };
    writeln!(
        io::stdout().lock(),
        "{}",
        json!({"slug":slug,"destination":destination,"settings":names(&bytes)?})
    )?;
    Ok(true)
}

fn set(slug: &str, destination: &str, wanted: &[String]) -> Result<bool> {
    let mut fresh = BTreeMap::new();
    for name in wanted {
        if !valid_name(name) || fresh.insert(name.as_str(), String::new()).is_some() {
            return Err("Names must be distinct valid .env names".into());
        }
    }
    if slug == WORKER_KEY_SLUG && destination.starts_with(WORKER_KEY_DESTINATION_PREFIX) {
        return Err(
            "Destinations of ac that begin with worker- hold one plain provider key; use import"
                .into(),
        );
    }
    // Read every value before taking the exclusive vault lock, so an idle prompt blocks no reader.
    let mut prompt = hidden::Prompt::start()?;
    for name in wanted {
        let value = prompt.read(name)?;
        if value.trim().is_empty() {
            return Err(format!("{name} was empty; nothing changed").into());
        }
        let line = format!("{name}={}\n", hidden::encode(&value));
        if settings(line.as_bytes())?[name.as_str()].one_line != Some(value.as_str()) {
            return Err(format!(
                "{name} must be one line without a backslash or both quote kinds; nothing changed"
            )
            .into());
        }
        fresh.insert(name.as_str(), value);
    }
    drop(prompt);
    let vault = sealed::Vault::open(slug, destination, true)?;
    let old = if vault.exists() {
        vault.read()?
    } else {
        Vec::new()
    };
    let mut merged = BTreeMap::new();
    if !old.is_empty() {
        for name in settings(&old)?.keys() {
            let value = decode(&old, name)?.ok_or("Vault setting is not a readable value")?;
            merged.insert((*name).to_owned(), value);
        }
    }
    for (name, value) in &fresh {
        merged.insert((*name).to_owned(), value.clone());
    }
    if merged.len() > 128 {
        return Err("Expected at most 128 unique .env names".into());
    }
    let document: String = merged
        .iter()
        .map(|(name, value)| format!("{name}={}\n", hidden::encode(value)))
        .collect();
    // Prove the new document reads back before the sealed scope is touched.
    for (name, value) in &merged {
        if decode(document.as_bytes(), name)?.as_deref() != Some(value.as_str()) {
            return Err(format!("{name} would not read back; nothing changed").into());
        }
    }
    let bytes = vault.replace(Some(document.as_bytes()))?;
    drop(vault); // release the exclusive lock before reading as a worker would
    for (name, value) in &fresh {
        if secret_value(slug, destination, name)? != *value {
            return Err(format!("{name} did not read back as entered").into());
        }
    }
    writeln!(
        io::stdout().lock(),
        "{}",
        json!({"slug":slug,"destination":destination,"settings":names(&bytes)?})
    )?;
    Ok(true)
}

fn project(slug: &str, destination: &str, key: &str, args: &[String]) -> Result<super::Command> {
    crate::journal::store::validate_key(key)?;
    if key.len() > 96 {
        return Err("Workspace request keys must be at most 96 bytes".into());
    }
    let bytes = sealed::Vault::open(slug, destination, false)?.read()?;
    let mut settings = names(&bytes)?
        .into_iter()
        .map(|(n, v)| (n.to_owned(), v))
        .collect();
    let (host, executor, expected) = match args {
        [flag] if flag == "--from-show" && !io::stdin().is_terminal() => {
            #[derive(serde::Deserialize)]
            struct Snapshot {
                repositories: Vec<super::repositories::Repository>,
            }
            // Pretty-printed show can be larger than the state response on the wire.
            const SHOW_MIB: u64 = 128;
            let mut input = io::stdin().lock().take((SHOW_MIB << 20) + 1);
            let snapshot = serde_json::from_reader::<_, Snapshot>(&mut input);
            // Check the extra byte before accepting EOF or reporting a cut-off document.
            if input.limit() == 0 {
                return Err(format!("Workspace snapshot exceeds {SHOW_MIB} MiB").into());
            }
            let view = match snapshot {
                Ok(view) => view,
                Err(error) if error.is_io() => return Err(error.into()),
                Err(_) => return Err("Invalid workspace snapshot".into()),
            };
            view.repositories
                .into_iter()
                .find(|r| r.slug == slug)
                .and_then(|mut r| r.release_targets.remove(destination))
                .ok_or("Release target missing from snapshot")?
                .refresh(&mut settings)?
        }
        [host, executor] => (host.clone(), executor.clone(), None),
        _ => return Err(HELP.into()),
    };
    Ok(super::Command::ReleaseTarget {
        slug: slug.to_owned(),
        destination: destination.to_owned(),
        host,
        executor,
        expected,
        settings,
    })
}

pub fn validate_target(slug: &str, destination: &str) -> Result<()> {
    if !super::repositories::generated::slug(super::provider::generated::provider_kind(slug), slug)
        || slug.len() > 32
        || !destination.starts_with(|c: char| c.is_ascii_alphanumeric())
        || destination.len() > 63
        || !destination
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
    {
        return Err("Invalid repository slug or deployment destination".into());
    }
    Ok(())
}

fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 128
        && !name.starts_with(|c: char| c.is_ascii_digit())
        && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

pub fn secret_value(slug: &str, destination: &str, name: &str) -> Result<String> {
    let home = std::path::PathBuf::from(std::env::var_os("HOME").ok_or("Missing HOME")?);
    secret_value_at(&home, slug, destination, name)
}

pub fn secret_value_at(home: &Path, slug: &str, destination: &str, name: &str) -> Result<String> {
    validate_target(slug, destination)?;
    if !valid_name(name) {
        return Err("Invalid .env name".into());
    }
    let bytes = sealed::Vault::open_for_reading(home, slug, destination)?.read()?;
    let parsed = settings(&bytes)?;
    let setting = parsed
        .get(name)
        .ok_or("Vault entry lacks the requested setting")?;
    if !setting.ready {
        return Err("Vault setting is empty".into());
    }
    decode(&bytes, name)?.ok_or_else(|| "Vault setting is not a readable value".into())
}

#[cfg(test)]
pub(crate) fn import_for_test(
    home: &Path,
    slug: &str,
    destination: &str,
    document: &[u8],
) -> Result<Vec<u8>> {
    validate_target(slug, destination)?;
    names(document)?;
    sealed::Vault::open_for_test(home, slug, destination)?.replace(Some(document))
}

fn decode(bytes: &[u8], target: &str) -> Result<Option<String>> {
    let text = std::str::from_utf8(bytes).map_err(|_| "Expected UTF-8 .env")?;
    if text.contains('\0') {
        return Err("Unexpected NUL in .env".into());
    }
    let mut lines = text.trim_start_matches('\u{feff}').lines();
    while let Some(line) = lines.next() {
        let line = line.trim_start();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let line = line
            .strip_prefix("export")
            .and_then(|s| s.strip_prefix(char::is_whitespace))
            .unwrap_or(line);
        let (name, raw) = line.split_once('=').ok_or("Expected NAME=value")?;
        let name = name.trim();
        let raw = raw.trim_start();
        let value = if let Some(quote @ ('\'' | '"' | '`')) = raw.chars().next() {
            let mut out = String::new();
            let mut part = &raw[1..];
            'quoted: loop {
                let mut escaped = false;
                let mut closed = None;
                for (index, c) in part.char_indices() {
                    if escaped {
                        out.push(match c {
                            'n' => '\n',
                            'r' => '\r',
                            't' => '\t',
                            other => other,
                        });
                        escaped = false;
                    } else if c == '\\' && quote != '\'' {
                        escaped = true;
                    } else if c == quote {
                        closed = Some(index);
                        break;
                    } else {
                        out.push(c);
                    }
                }
                if let Some(index) = closed {
                    let tail = part[index + 1..].trim_start();
                    if !tail.is_empty() && !tail.starts_with('#') {
                        return Err("Unexpected text after quoted value".into());
                    }
                    break 'quoted out;
                }
                if escaped {
                    return Err("Unterminated escape in vault value".into());
                }
                let Some(next) = lines.next() else {
                    return Err("Unterminated quoted value".into());
                };
                out.push('\n');
                part = next;
            }
        } else {
            let bare = raw.trim_end();
            if bare.starts_with('#') {
                String::new()
            } else {
                bare.split_once(" #")
                    .map_or(bare, |(value, _)| value.trim_end())
                    .to_owned()
            }
        };
        if name == target {
            return Ok(Some(value));
        }
    }
    Ok(None)
}

fn input() -> Result<Vec<u8>> {
    if io::stdin().is_terminal() {
        return Err("Redirect a complete .env on stdin".into());
    }
    let mut bytes = Vec::new();
    io::stdin().take(LIMIT as u64 + 1).read_to_end(&mut bytes)?;
    if bytes.len() > LIMIT {
        return Err("Input exceeds 1 MiB".into());
    }
    Ok(bytes)
}

fn names(input: &[u8]) -> Result<BTreeMap<&str, bool>> {
    Ok(settings(input)?
        .into_iter()
        .map(|(name, setting)| (name, setting.ready))
        .collect())
}

struct Setting<'a> {
    ready: bool,
    one_line: Option<&'a str>,
}

// Preserve the document verbatim. Skip quoted continuations so a line inside
// a multiline secret can never appear in the public setting names.
fn settings(input: &[u8]) -> Result<BTreeMap<&str, Setting<'_>>> {
    let text = std::str::from_utf8(input).map_err(|_| "Expected UTF-8 .env")?;
    if text.contains('\0') {
        return Err("Unexpected NUL in .env".into());
    }
    let mut lines = text.trim_start_matches('\u{feff}').lines();
    let mut settings = BTreeMap::new();
    while let Some(line) = lines.next() {
        let line = line.trim_start();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let line = line
            .strip_prefix("export")
            .and_then(|s| s.strip_prefix(char::is_whitespace))
            .unwrap_or(line);
        let (name, raw) = line.split_once('=').ok_or("Expected NAME=value")?;
        let name = name.trim();
        if name.is_empty()
            || name.len() > 128
            || name.starts_with(|c: char| c.is_ascii_digit())
            || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
        {
            return Err("Invalid .env name".into());
        }
        let value = raw.trim_start();
        let mut one_line = None;
        let ready = if let Some(quote @ ('\'' | '"' | '`')) = value.chars().next() {
            let mut first = true;
            let mut part = &value[1..];
            loop {
                let mut escaped = false;
                if let Some(end) = part.find(|c| {
                    let closes = c == quote && !escaped;
                    escaped = c == '\\' && !escaped;
                    closes
                }) {
                    let tail = part[end + 1..].trim_start();
                    if !tail.is_empty() && !tail.starts_with('#') {
                        return Err("Unexpected text after quoted value".into());
                    }
                    if first && end > 0 && quote != '`' && !part[..end].contains('\\') {
                        one_line = Some(&part[..end]);
                    }
                    break !first || end > 0;
                }
                first = false;
                part = lines.next().ok_or("Unterminated quoted value")?;
            }
        } else {
            let bare = value.trim_end();
            let ready = !bare.starts_with('#') && !bare.is_empty();
            let plain = |c: char| !c.is_whitespace() && !"'\"`\\$".contains(c);
            if ready && bare.chars().all(plain) {
                one_line = Some(bare);
            }
            ready
        };
        if settings.insert(name, Setting { ready, one_line }).is_some() || settings.len() > 128 {
            return Err("Expected at most 128 unique .env names".into());
        }
    }
    if settings.is_empty() {
        return Err("No settings found".into());
    }
    Ok(settings)
}

#[test]
fn a_worker_key_is_read_only_from_one_plain_line() {
    let document = b"export BARE=sk-1 \nSINGLE='a b'\nDOUBLE=\"c d\" # note\nCOMMENTED=v # c\nHALF=sk-\"x\"\nREFERENCE=$OTHER\nTICK=`x`\nESCAPED=\"a\\\"b\"\nMULTI='first\nINSIDE=never'\nEMPTY=\n";
    let read = settings(document).unwrap();
    let one_line = |name: &str| read[name].one_line;
    assert_eq!(one_line("BARE"), Some("sk-1"));
    assert_eq!(one_line("SINGLE"), Some("a b"));
    assert_eq!(one_line("DOUBLE"), Some("c d"));
    for unread in ["COMMENTED", "HALF", "REFERENCE", "TICK", "ESCAPED", "MULTI"] {
        assert!(read[unread].ready, "{unread} is set");
        assert_eq!(one_line(unread), None, "{unread}");
    }
    assert!(!read["EMPTY"].ready && one_line("EMPTY").is_none());
    assert!(!read.contains_key("INSIDE"));
    assert!(names(document).unwrap()["MULTI"]);
}

#[test]
fn secret_values_include_multiline_quoted_and_escaped_forms() {
    let document = b"TOKEN='first\nsecond'\nDOUBLE=\"a\\\"b\"\nTICK=`c d`\nPLAIN=bare # note\n";
    assert_eq!(
        decode(document, "TOKEN").unwrap().as_deref(),
        Some("first\nsecond")
    );
    assert_eq!(decode(document, "DOUBLE").unwrap().as_deref(), Some("a\"b"));
    assert_eq!(decode(document, "TICK").unwrap().as_deref(), Some("c d"));
    assert_eq!(decode(document, "PLAIN").unwrap().as_deref(), Some("bare"));
    assert_eq!(decode(document, "MISSING").unwrap(), None);
}

#[test]
fn secret_value_rejects_invalid_targets_and_names() {
    let home = std::env::temp_dir();
    assert_eq!(
        secret_value_at(&home, "../ac", "decisions", "OPENAI_API_KEY")
            .unwrap_err()
            .to_string(),
        "Invalid repository slug or deployment destination"
    );
    assert_eq!(
        secret_value_at(&home, "ac", "../decisions", "OPENAI_API_KEY")
            .unwrap_err()
            .to_string(),
        "Invalid repository slug or deployment destination"
    );
    assert_eq!(
        secret_value_at(&home, "ac", "decisions", "bad name")
            .unwrap_err()
            .to_string(),
        "Invalid .env name"
    );
}
