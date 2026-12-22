use super::super::reply_config::folder;
use super::memory::{now, settled};
use crate::storage;
use serde_json::{Value, json};
use std::{
    cell::RefCell,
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

pub(super) enum Limit {
    Block,
    Tell,
    Quiet,
}

fn stop_limit(
    session: &str,
    identity: &str,
    unanswered: &[String],
    later: &mut Option<(fs::File, String)>,
) -> Limit {
    let Some(mut file) = reply_file("reply-stop", session) else {
        return Limit::Tell;
    };
    if file.lock().is_err() {
        return Limit::Tell;
    }
    let mut old = String::new();
    if file.read_to_string(&mut old).is_err() {
        return Limit::Tell;
    }
    let mut lines = old.lines();
    let first = lines.next().unwrap_or("");
    let mut told: Vec<&str> = lines.collect();
    let (last, count) = first.split_once(' ').unwrap_or(("", "0"));
    let count = if last == identity {
        count.parse::<u32>().unwrap_or(0)
    } else {
        0
    };
    let unnamed: Vec<&str> = unanswered
        .iter()
        .map(String::as_str)
        .filter(|item| !told.contains(item))
        .collect();
    let limit = if count < 3 {
        Limit::Block
    } else if unnamed.is_empty() {
        Limit::Quiet
    } else {
        Limit::Tell
    };
    let next = count.saturating_add(1).min(4);
    let mut text = format!("{identity} {next}\n");
    for item in told {
        text += &format!("{item}\n");
    }
    if replace(&mut file, &text).is_err() {
        return Limit::Tell;
    }
    if matches!(limit, Limit::Tell) {
        for item in unnamed {
            text += &format!("{item}\n");
        }
        *later = Some((file, text));
    }
    limit
}

fn replace(mut file: &fs::File, text: &str) -> std::io::Result<()> {
    file.rewind()?;
    file.write_all(text.as_bytes())?;
    file.set_len(text.len() as u64)
}

enum Memory {
    Held(fs::File),
    Busy,
    Unsaved,
}

pub(super) struct Faults {
    memory: Memory,
    stop: bool,
    silent: bool,
    faults: RefCell<Option<String>>,
    limit: RefCell<Option<(fs::File, String)>>,
}

impl Faults {
    pub(super) fn observe(session: &str, stop: bool, silent: bool) -> Self {
        let memory = match reply_file("reply-fault", session) {
            None => Memory::Unsaved,
            Some(file) => match file.try_lock() {
                Ok(()) => Memory::Held(file),
                Err(fs::TryLockError::WouldBlock) => Memory::Busy,
                Err(fs::TryLockError::Error(_)) => Memory::Unsaved,
            },
        };
        Self {
            memory,
            stop,
            silent,
            faults: RefCell::default(),
            limit: RefCell::default(),
        }
    }

    pub(super) fn stop_limit(&self, session: &str, identity: &str, unanswered: &[String]) -> Limit {
        stop_limit(session, identity, unanswered, &mut self.limit.borrow_mut())
    }

    pub(super) fn delivered(self) {
        if let (Memory::Held(file), Some(text)) = (&self.memory, self.faults.into_inner()) {
            let _ = replace(file, &text);
        }
        if let Some((file, text)) = self.limit.into_inner() {
            let _ = replace(&file, &text);
        }
    }

    pub(super) fn settle(&self, kind: &str, details: &[String]) -> Vec<String> {
        self.record(kind, details, false)
    }

    pub(super) fn settle_held(&self, held: &[String]) -> Vec<String> {
        self.record("route", held, true)
    }

    fn record(&self, kind: &str, details: &[String], absent_succeeded: bool) -> Vec<String> {
        let tell = !self.silent;
        let unsaved = || if tell { details.to_vec() } else { Vec::new() };
        let mut file = match &self.memory {
            Memory::Held(file) => file,
            Memory::Busy => return Vec::new(),
            Memory::Unsaved => return unsaved(),
        };
        let mut pending = self.faults.borrow_mut();
        let old = match pending.take() {
            Some(text) => text,
            None => {
                let mut old = String::new();
                if file.rewind().is_err() || file.read_to_string(&mut old).is_err() {
                    return unsaved();
                }
                old
            }
        };
        let channel = if self.stop { "stop" } else { "tool" };
        let (text, fresh) = settled(&old, channel, kind, details, absent_succeeded, tell, now());
        *pending = Some(text);
        fresh
    }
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
