use super::super::{client::TIMED_OUT, reply_config::folder};
use crate::storage;
use serde_json::{Value, json};
use std::{
    fs,
    io::{Read, Seek, Write},
    time::{SystemTime, UNIX_EPOCH},
};

const QUIET_SECONDS: u64 = 600;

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

#[derive(Clone, Copy)]
enum Scope {
    Channel,
    Held { tell: bool },
}

enum Memory {
    Held(fs::File),
    Busy,
    Unsaved,
}

pub(super) struct Faults {
    memory: Memory,
    stop: bool,
}

impl Faults {
    pub(super) fn observe(session: &str, stop: bool) -> Self {
        let memory = match reply_file("reply-fault", session) {
            None => Memory::Unsaved,
            Some(file) => match file.try_lock() {
                Ok(()) => Memory::Held(file),
                Err(fs::TryLockError::WouldBlock) => Memory::Busy,
                Err(fs::TryLockError::Error(_)) => Memory::Unsaved,
            },
        };
        Self { memory, stop }
    }

    pub(super) fn settle(&self, kind: &str, details: &[String]) -> Vec<String> {
        self.record(kind, details, Scope::Channel)
    }

    pub(super) fn settle_held(&self, held: &[String], tell: bool) -> Vec<String> {
        self.record("route", held, Scope::Held { tell })
    }

    fn record(&self, kind: &str, details: &[String], scope: Scope) -> Vec<String> {
        let unsaved = || match scope {
            Scope::Held { tell: false } => Vec::new(),
            _ => details.to_vec(),
        };
        let mut file = match &self.memory {
            Memory::Held(file) => file,
            Memory::Busy => return Vec::new(),
            Memory::Unsaved => return unsaved(),
        };
        let mut old = String::new();
        if file.rewind().is_err() || file.read_to_string(&mut old).is_err() {
            return unsaved();
        }
        let channel = if self.stop { "stop" } else { "tool" };
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |now| now.as_secs());
        let (text, fresh) = settled(&old, channel, kind, details, scope, now);
        if old != text
            && (file.rewind().is_err()
                || file.write_all(text.as_bytes()).is_err()
                || file.set_len(text.len() as u64).is_err())
        {
            return unsaved();
        }
        fresh
    }
}

fn settled(
    old: &str,
    channel: &str,
    kind: &str,
    details: &[String],
    scope: Scope,
    now: u64,
) -> (String, Vec<String>) {
    let stamp = format!("last {kind} ");
    let last = old
        .lines()
        .find_map(|line| line.strip_prefix(&stamp)?.parse::<u64>().ok());
    let recent = last.is_some_and(|last| now.saturating_sub(last) < QUIET_SECONDS);
    let unstamped: String = old
        .split_inclusive('\n')
        .filter(|line| !line.starts_with(&stamp))
        .collect();
    let (mut text, fresh) = next(&unstamped, channel, kind, details, scope);
    if details.iter().any(|detail| detail == TIMED_OUT) {
        text += &format!("{stamp}{now}\n");
    } else if recent {
        let timeout = format!(" {kind} {TIMED_OUT}\n");
        let kept = |line: &&str| line.ends_with(&timeout) && !text.contains(*line);
        let kept: String = unstamped.split_inclusive('\n').filter(kept).collect();
        text += &kept;
        text += &format!("{stamp}{}\n", last.unwrap_or(now));
    }
    (text, fresh)
}

fn next(
    old: &str,
    channel: &str,
    kind: &str,
    details: &[String],
    scope: Scope,
) -> (String, Vec<String>) {
    let one_line = |text: &str| text.replace('\n', " ");
    let entry = |detail: &str| format!("{channel} {kind} {}", one_line(detail));
    let keeps = |line: &&str| {
        let mut words = line.splitn(3, ' ');
        let (line_channel, line_kind, detail) =
            (words.next(), words.next(), words.next().unwrap_or(""));
        let current = details.iter().any(|d| one_line(d) == detail);
        let mine = match scope {
            Scope::Channel if !details.is_empty() => line_channel == Some(channel),
            _ => true,
        };
        line_kind != Some(kind) || current || !mine
    };
    let mut lines: Vec<String> = old.lines().filter(keeps).map(str::to_owned).collect();
    let fresh: Vec<String> = details
        .iter()
        .filter(|_| !matches!(scope, Scope::Held { tell: false }))
        .filter(|detail| !old.lines().any(|line| line == entry(detail)))
        .cloned()
        .collect();
    lines.extend(fresh.iter().map(|detail| entry(detail)));
    let text = lines.iter().map(|line| format!("{line}\n")).collect();
    (text, fresh)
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

#[cfg(test)]
mod tests;
