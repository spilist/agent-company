pub use super::generated::Command;
use crate::journal::Journal;
use serde::{Deserialize, Serialize};

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    pub key: String,
    pub actor: String,
    pub command: Command,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Engine {
    Codex,
    Claude,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct Session {
    pub id: String,
    pub engine: Engine,
    pub provider_session: String,
    pub label: String,
    pub registered_at: String,
}

#[derive(Serialize)]
pub struct Thread {
    pub task: String,
    pub session: String,
}

#[derive(Serialize)]
pub struct Comment {
    pub sequence: i64,
    pub id: String,
    pub task: String,
    pub actor: String,
    pub body: String,
    pub recorded_at: String,
    pub acknowledged_by: Vec<String>,
}

#[derive(Serialize)]
pub struct View {
    pub schema: &'static str,
    pub journal: Journal,
    pub sessions: Vec<Session>,
    pub threads: Vec<Thread>,
    pub comments: Vec<Comment>,
    pub wiki: super::wiki::Wiki,
}
