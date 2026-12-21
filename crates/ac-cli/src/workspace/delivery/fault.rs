use super::super::reply_config::folder;
use crate::storage;
use serde_json::{Value, json};
use std::{
    fs,
    io::{Read, Seek, Write},
};

pub(super) fn reply_file(directory: &str, session: &str) -> Option<fs::File> {
    let dir = folder(directory)?;
    storage::create_directory(&dir).ok()?;
    fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(dir.join(session))
        .ok()
}

pub(super) fn remember(mut file: fs::File, identity: &str) -> std::io::Result<bool> {
    let mut previous = String::new();
    file.read_to_string(&mut previous)?;
    if previous == identity {
        return Ok(false);
    }
    file.rewind()?;
    file.write_all(identity.as_bytes())?;
    file.set_len(identity.len() as u64)?;
    Ok(true)
}

pub(super) fn stop_limit(session: &str, identity: &str) -> bool {
    let Some(mut file) = reply_file("reply-stop", session) else {
        return false;
    };
    if file.lock().is_err() {
        return false;
    }
    let mut old = String::new();
    if file.read_to_string(&mut old).is_err() {
        return false;
    }
    let (last, count) = old.trim().split_once(' ').unwrap_or(("", "0"));
    let count = if last == identity {
        count.parse::<u32>().unwrap_or(0)
    } else {
        0
    };
    let next = count.saturating_add(1).min(4);
    if file.set_len(0).is_err()
        || file.rewind().is_err()
        || writeln!(file, "{identity} {next}").is_err()
    {
        return false;
    }
    count < 3
}

pub(super) fn settle(session: &str, stop: bool, kind: &str, details: &[String]) -> Vec<String> {
    record(session, stop, kind, details, None)
}

pub(super) fn settle_held(session: &str, stop: bool, held: &[String], tell: bool) -> Vec<String> {
    record(session, stop, "route", held, Some(tell))
}

fn record(
    session: &str,
    stop: bool,
    kind: &str,
    details: &[String],
    snapshot: Option<bool>,
) -> Vec<String> {
    let unsaved = || match snapshot {
        Some(false) => Vec::new(),
        _ => details.to_vec(),
    };
    let channel = if stop { "stop" } else { "tool" };
    let held = folder("reply-fault")
        .map(|dir| dir.join(session))
        .is_some_and(|path| fs::metadata(path).is_ok_and(|m| m.len() > 0));
    if details.is_empty() && !held {
        return Vec::new();
    }
    let Some(mut file) = reply_file("reply-fault", session) else {
        return unsaved();
    };
    let mut old = String::new();
    if file.lock().is_err() || file.read_to_string(&mut old).is_err() {
        return unsaved();
    }
    let one_line = |text: &str| text.replace('\n', " ");
    let entry = |channel: &str, detail: &str| format!("{channel} {kind} {}", one_line(detail));
    let keeps = |line: &&str| {
        let mut words = line.splitn(3, ' ');
        let (line_channel, line_kind, detail) =
            (words.next(), words.next(), words.next().unwrap_or(""));
        let current = details.iter().any(|d| one_line(d) == detail);
        if details.is_empty() || snapshot.is_some() {
            return line_kind != Some(kind) || current;
        }
        line_channel != Some(channel) || line_kind != Some(kind) || current
    };
    let mut lines: Vec<&str> = old.lines().filter(keeps).collect();
    let fresh: Vec<String> = details
        .iter()
        .filter(|_| snapshot != Some(false))
        .filter(|detail| !old.lines().any(|line| line == entry(channel, detail)))
        .cloned()
        .collect();
    let added: Vec<String> = fresh.iter().map(|detail| entry(channel, detail)).collect();
    lines.extend(added.iter().map(String::as_str));
    let text: String = lines.iter().map(|line| format!("{line}\n")).collect();
    if old != text
        && (file.rewind().is_err()
            || file.write_all(text.as_bytes()).is_err()
            || file.set_len(text.len() as u64).is_err())
    {
        return unsaved();
    }
    fresh
}

pub(super) fn with_notice(output: &str, notice: &str) -> String {
    let Ok(mut value) = serde_json::from_str::<Value>(output) else {
        return output.to_owned();
    };
    let append = |text: &mut Value| {
        if let Some(old) = text.as_str() {
            *text = json!(format!("{old}\n{notice}"));
        }
    };
    if let Some(fields) = value.as_object_mut() {
        let message = fields.get("systemMessage").and_then(Value::as_str);
        let message = message.map_or_else(|| notice.to_owned(), |m| format!("{m}\n{notice}"));
        fields.insert("systemMessage".into(), json!(message));
        if let Some(reason) = fields.get_mut("reason") {
            append(reason);
        }
        if let Some(inner) = fields.get_mut("hookSpecificOutput") {
            for key in ["permissionDecisionReason", "additionalContext"] {
                if let Some(text) = inner.get_mut(key) {
                    append(text);
                }
            }
        }
    }
    format!("{value}\n")
}
