use super::generated::Receiver;
use serde::{Deserialize, Serialize};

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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pane: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub legacy: Option<serde_json::Value>,
}

#[derive(Serialize)]
pub struct Attempt {
    #[serde(flatten)]
    pub delivery: Delivery,
    pub sent_at: String,
    pub seen_at: Option<String>,
}

#[derive(Deserialize, Serialize, PartialEq)]
pub struct Observation {
    pub session: String,
    pub receiver: Receiver,
    pub label: String,
    pub detail: String,
    pub observed_at: String,
}

#[derive(Serialize)]
pub struct Pending {
    pub thread: String,
    pub session: String,
    pub count: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub due_at: Option<String>,
}

#[derive(Serialize)]
pub struct Projection {
    pub attempts: Vec<Attempt>,
    pub receivers: Vec<Observation>,
    pub pending: Vec<Pending>,
}
