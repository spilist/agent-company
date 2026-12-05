pub use super::generated::{Capability, Command};
use crate::journal::{Journal, Source};
use serde::{Deserialize, Serialize};

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    pub key: String,
    pub actor: String,
    pub command: Command,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ClientRequest {
    pub key: String,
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

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Target {
    Task {
        id: String,
    },
    Mission {
        id: String,
    },
    Session {
        id: String,
    },
    Main,
    Document {
        id: String,
        reference: String,
        version: String,
        anchor: Option<String>,
    },
}
impl Target {
    pub fn key(&self) -> String {
        match self {
            Self::Task { id } => format!("task:{id}"),
            Self::Mission { id } => format!("mission:{id}"),
            Self::Session { id } => format!("session:{id}"),
            Self::Main => "main".into(),
            Self::Document { id, .. } => format!("document:{id}"),
        }
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Scope {
    Company,
    Target { key: String },
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Grant {
    pub id: String,
    pub issuer: String,
    pub session: String,
    pub scope: Scope,
    pub capabilities: Vec<Capability>,
    pub source: Source,
    pub reason: String,
    pub recorded_at: String,
}

#[derive(Debug, Serialize)]
pub struct GrantView {
    #[serde(flatten)]
    pub grant: Grant,
    pub revoked_at: Option<String>,
    pub revocation_reason: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Authority {
    Commander,
    Grant { id: String },
}

#[derive(Debug, Serialize)]
pub struct Thread {
    pub id: String,
    pub target: Target,
    pub revision: u64,
    pub generation: u64,
    pub session: Option<String>,
    pub coverage: super::wiki::Coverage,
    pub basis: super::wiki::Basis,
}

#[derive(Serialize)]
pub struct Comment {
    pub sequence: i64,
    pub id: String,
    pub thread: String,
    pub actor: String,
    pub body: String,
    pub recorded_at: String,
    pub source: Source,
    pub acknowledged_by: Vec<String>,
}

#[derive(Serialize)]
pub struct View {
    pub schema: &'static str,
    pub actor: Option<String>,
    pub journal: Journal,
    pub sessions: Vec<Session>,
    pub grants: Vec<GrantView>,
    pub threads: Vec<Thread>,
    pub comments: Vec<Comment>,
    pub wiki: super::wiki::Wiki,
    pub delivery: super::delivery::Projection,
}
