mod claude;
mod codex;

use serde::{Deserialize, Serialize};
use serde_json::Value;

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

pub trait Agent: Sync {
    fn decode(&self, record: &Value) -> Result<Decoded>;
    fn owns(&self, row: &Value) -> bool;
    fn marks(&self, row: &Value) -> Marks;
    fn lineage(&self, path: &str, session: &str, first: Option<&Value>) -> Lineage;
}

const AGENTS: [(&str, &dyn Agent); 2] = [("claude", &claude::Claude), ("codex", &codex::Codex)];

pub fn agent(name: &str) -> Option<&'static dyn Agent> {
    AGENTS
        .iter()
        .find(|(id, _)| *id == name)
        .map(|(_, agent)| *agent)
}

pub fn marks(event: &Event) -> Marks {
    let row = &event.record["payload"];
    let owner = AGENTS.iter().find(|(_, agent)| agent.owns(row));
    owner.map(|(_, agent)| agent.marks(row)).unwrap_or_default()
}

/// Whether journal admission may cite the event as a person's source. Codex events keep the
/// role-only rule until their origin migration; a Claude Code event needs a recorded human origin.
pub fn citable(event: &Event) -> bool {
    event.role == "user" && (event.origin == "user" || claude::row(event).is_none())
}

pub fn record(record: &Value) -> Result<Decoded> {
    codex::Codex.decode(record)
}

fn required<'a>(object: &'a Value, name: &str) -> Result<&'a str> {
    object[name]
        .as_str()
        .filter(|text| !text.is_empty())
        .ok_or_else(|| format!("missing or empty {name}").into())
}
