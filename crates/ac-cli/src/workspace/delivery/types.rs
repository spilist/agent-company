use super::generated::{Receiver, Refusal};
use serde::{Deserialize, Serialize};

#[derive(Deserialize, Serialize, PartialEq)]
pub struct Message {
    pub id: String,
    pub digest: String,
    /// For a correction, the amendment the receiver held before it; zero is the original text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub corrects: Option<u64>,
}

#[derive(Deserialize, Serialize)]
pub struct Delivery {
    pub id: String,
    pub session: String,
    pub provider_session: String,
    /// The overlord host name that typed it; absence is the controller's own host.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub host: Option<String>,
    pub thread: String,
    pub generation: u64,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hook: bool,
    /// The request log's last sequence when the claim committed; absent on earlier attempts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub log: Option<u64>,
    pub messages: Vec<Message>,
}

#[derive(Serialize)]
pub struct Attempt {
    #[serde(flatten)]
    pub delivery: Delivery,
    pub sent_at: String,
    pub seen_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub problem: Option<String>,
}

#[derive(Deserialize, Serialize)]
pub struct Observation {
    pub session: String,
    pub receiver: Receiver,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub label: String,
    pub detail: String,
    #[serde(default)]
    pub action: String,
    #[serde(default)]
    pub blocked: bool,
    pub observed_at: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub refused: Vec<Message>,
    /// Why `refused` was refused; absent on observations stored before the cause was kept,
    /// which therefore never read as a confirmed input-box obstruction.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refusal: Option<Refusal>,
}

#[derive(Deserialize, Serialize)]
pub struct PendingMessage {
    pub id: String,
    pub actor: String,
    pub recorded_at: String,
    pub body: String,
    pub digest: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub amended_at: Option<String>,
}

#[derive(Serialize)]
pub struct Pending {
    pub thread: String,
    pub session: String,
    pub count: usize,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub commander: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub messages: Vec<PendingMessage>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub due_at: Option<String>,
}

#[derive(Serialize)]
pub struct PriorMain {
    pub session: String,
    pub evidence: String,
    pub attempt: Option<String>,
}

#[derive(Serialize)]
pub struct Projection {
    #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub prior_main: std::collections::BTreeMap<String, PriorMain>,
    pub attempts: Vec<Attempt>,
    pub receivers: Vec<Observation>,
    pub pending: Vec<Pending>,
}

pub(super) enum Channel<'a> {
    Hook(u64),
    Pane(&'a mut String),
}
