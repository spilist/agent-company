use super::generated::Phase;
use crate::journal::Evidence;
use serde::{Deserialize, Serialize};

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    pub key: String,
    pub command: Command,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(tag = "operation", rename_all = "snake_case", deny_unknown_fields)]
pub enum Command {
    Poll {
        provider_session: String,
        availability: Availability,
        detail: String,
    },
    Record {
        delivery: String,
        outcome: Outcome,
    },
    Received {
        delivery: String,
        digest: String,
    },
    Retry {
        delivery: String,
        non_submission: Option<Evidence>,
        quiescence: Option<Evidence>,
    },
}

pub use super::generated::Availability;

#[derive(Debug, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Outcome {
    Accepted { submission: String },
    Uncertain { problem: String },
}

#[derive(Deserialize, Serialize)]
pub struct Connector {
    pub session: String,
    pub provider_session: String,
    pub availability: Availability,
    pub detail: String,
    pub observed_at: String,
}

#[derive(Deserialize, Serialize)]
pub struct Message {
    pub id: String,
    pub digest: String,
}

#[derive(Deserialize, Serialize)]
pub struct Delivery {
    pub id: String,
    pub session: String,
    pub provider_session: String,
    pub thread: String,
    pub generation: u64,
    pub messages: Vec<Message>,
    pub digest: String,
    pub created_at: String,
}

#[derive(Serialize)]
pub struct Attempt {
    #[serde(flatten)]
    pub delivery: Delivery,
    pub phase: Phase,
    /// The words the attempt is shown with.
    pub label: &'static str,
    /// What its reader is told beside its phase.
    pub note: super::generated::Note,
    pub current: bool,
    pub messages_received: bool,
    pub native_id: Option<String>,
    pub submitted_at: Option<String>,
    pub received_at: Option<String>,
    pub problem: Option<String>,
    pub recovery: Option<serde_json::Value>,
}

#[derive(Serialize)]
pub struct Pending {
    pub thread: String,
    pub session: String,
    pub count: usize,
    pub blocked_by: Option<String>,
    /// When held input becomes claimable; absent when the conversation is due already.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub due_at: Option<String>,
}

#[derive(Serialize)]
pub struct Projection {
    pub attempts: Vec<Attempt>,
    pub connectors: Vec<Connector>,
    pub pending: Vec<Pending>,
}
