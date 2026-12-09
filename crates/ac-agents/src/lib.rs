mod claude;
mod codex;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::HashMap,
    ffi::OsString,
    path::{Path, PathBuf},
};

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

#[derive(Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct Event {
    pub id: String,
    pub timestamp: String,
    pub kind: String,
    pub role: String,
    pub origin: String,
    pub content: Vec<Value>,
    pub record: Value,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Marks {
    pub person: bool,
    pub automated: bool,
    pub meta: bool,
    pub summary: bool,
    pub sidechain: bool,
    pub headless: bool,
}

#[derive(Default)]
pub struct Decoded {
    pub session: Option<String>,
    pub event: Option<Event>,
    pub ordinal: Option<u64>,
    pub rollback: bool,
}

#[derive(Clone)]
pub struct Base {
    pub rollout: String,
    pub end_ordinal: u64,
    pub end_byte: u64,
}

pub struct Lineage {
    pub rollout: Option<String>,
    pub base: std::result::Result<Option<Base>, String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Moment {
    Prompt,
    Start,
    Resume,
    Clear,
    Compact,
    Other,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Hook {
    pub moment: Moment,
    pub session: String,
    pub turn: String,
    pub prompt: Option<String>,
    pub transcript: Option<String>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Turn {
    pub origin: &'static str,
    pub text: String,
}

pub type Vars = HashMap<OsString, OsString>;

#[derive(Default)]
pub struct Located {
    pub path: Option<PathBuf>,
    pub checkout: Option<String>,
    pub kind: Option<&'static str>,
}

pub struct Start {
    pub argv: Vec<OsString>,
    pub exit: &'static str,
}

fn start(head: &[&str], writable: &[PathBuf], tail: &[&str], prompt: &Path) -> Start {
    let mut argv: Vec<OsString> = head.iter().map(Into::into).collect();
    for directory in writable {
        argv.extend(["--add-dir".into(), directory.into()]);
    }
    argv.extend(tail.iter().map(Into::into));
    argv.push(format!("Read the file {} and do what it says.", prompt.display()).into());
    Start {
        argv,
        exit: "/exit",
    }
}

pub trait Agent: Sync {
    fn interactive(&self, writable: &[PathBuf], prompt: &Path) -> Start;
    fn decode(&self, record: &Value) -> Result<Decoded>;
    fn owns(&self, row: &Value) -> bool;
    fn marks(&self, row: &Value) -> Marks;
    fn lineage(&self, path: &str, session: &str, first: Option<&Value>) -> Lineage;
    fn locate(&self, vars: &Vars, session: &str, transcript: Option<&str>) -> Located;
    fn turns(&self, records: &[Value]) -> (Vec<Turn>, Option<&'static str>);
}

type Named = (&'static str, &'static dyn Agent);

static AGENTS: [Named; 2] = [("claude", &claude::Claude), ("codex", &codex::Codex)];

pub fn ids() -> impl Iterator<Item = &'static str> {
    AGENTS.iter().map(|(id, _)| *id)
}

pub fn agent(name: &str) -> Option<&'static dyn Agent> {
    AGENTS
        .iter()
        .find(|(id, _)| *id == name)
        .map(|(_, agent)| *agent)
}

fn owner(recorded: Option<&str>, event: &Event) -> Option<&'static Named> {
    let owns = |(id, agent): &&Named| {
        recorded.is_none_or(|name| *id == name) && agent.owns(&event.record["payload"])
    };
    AGENTS.iter().find(owns)
}

pub fn marks(recorded: Option<&str>, event: &Event) -> Marks {
    owner(recorded, event).map_or_else(Marks::default, |(_, agent)| {
        agent.marks(&event.record["payload"])
    })
}

/// Whether journal admission may cite the event as a person's source. Codex events keep the
/// role-only rule until their origin migration; a Claude Code event needs a recorded human origin;
/// an event no adapter owns is never a source.
pub fn citable(recorded: Option<&str>, event: &Event) -> bool {
    let owner = owner(recorded, event).filter(|_| event.role == "user");
    owner.is_some_and(|(id, _)| event.origin == "user" || *id == "codex")
}

pub fn record(recorded: Option<&str>, record: &Value) -> Result<Decoded> {
    let name = recorded.unwrap_or("codex");
    let agent = agent(name).ok_or_else(|| format!("unknown agent {name}"))?;
    agent.decode(record)
}

pub fn hook(event: &Value) -> Result<Option<Hook>> {
    let moment = match (event["hook_event_name"].as_str(), event["source"].as_str()) {
        (Some("UserPromptSubmit"), _) => Moment::Prompt,
        (Some("SessionStart"), Some("startup")) => Moment::Start,
        (Some("SessionStart"), Some("resume")) => Moment::Resume,
        (Some("SessionStart"), Some("clear")) => Moment::Clear,
        (Some("SessionStart"), Some("compact")) => Moment::Compact,
        (Some("SessionStart"), _) => Moment::Other,
        _ => return Ok(None),
    };
    let text = |key: &str| event[key].as_str().filter(|text| !text.is_empty());
    let session = match (moment, text("session_id")) {
        (_, Some(session)) => session,
        (Moment::Other, None) => "",
        _ => return Err("missing session_id".into()),
    };
    let prompt = text("prompt").filter(|_| moment == Moment::Prompt);
    Ok(Some(Hook {
        moment,
        session: session.into(),
        turn: event["turn_id"].as_str().unwrap_or_default().into(),
        prompt: prompt.map(str::to_owned),
        transcript: text("transcript_path").map(str::to_owned),
    }))
}

fn text(content: &[Value], kind: &str) -> String {
    let parts = content.iter().filter(|part| part["type"] == kind);
    let parts: Vec<&str> = parts.filter_map(|part| part["text"].as_str()).collect();
    parts.join("\n")
}

fn required<'a>(object: &'a Value, name: &str) -> Result<&'a str> {
    object[name]
        .as_str()
        .filter(|text| !text.is_empty())
        .ok_or_else(|| format!("missing or empty {name}").into())
}

#[cfg(test)]
mod tests;
