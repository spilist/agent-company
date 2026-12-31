use super::generated::{Receiver, Refusal};
use crate::threads::types::Thread;
use ac_agents::Result;
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use std::path::Path;

type Live<C> = fn(&Connection, &[Thread<C>]) -> Result<Vec<String>>;

pub struct Notices<C = ()> {
    pub live: Live<C>,
    pub retired: fn(&Connection) -> Result<Vec<String>>,
    pub sources: fn(&Connection) -> Result<Vec<String>>,
    pub answered: fn(&str, &str, &str, bool) -> bool,
    pub subject: fn(&str) -> Option<String>,
}

#[cfg(test)]
impl<C> Notices<C> {
    pub const NONE: Self = Self {
        live: |_, _| Ok(vec![]),
        retired: |_| Ok(vec![]),
        sources: |_| Ok(vec![]),
        answered: |_, _, _, _| false,
        subject: |_| None,
    };
}

pub struct Checks {
    pub notices: Notices,
    pub retired: fn(&Connection, &Path, &str) -> Result<bool>,
}

#[cfg(test)]
impl Checks {
    pub const NONE: Self = Self {
        notices: Notices::NONE,
        retired: |_, _, _| Ok(false),
    };
}

pub const UNKNOWN: &str = "Unknown · ";

pub fn told(seen: &Observation) -> Option<String> {
    match seen.receiver {
        Receiver::Question => Some("its terminal has a question open".to_owned()),
        Receiver::Unanswered => Some(format!(
            "{UNKNOWN}Overlord did not answer, so whether it still runs cannot be read"
        )),
        Receiver::Ambiguous => Some(seen.label.trim_start_matches("Waiting: ").to_owned()),
        _ => None,
    }
}

#[derive(Clone, Deserialize, Serialize, PartialEq)]
pub struct Message {
    pub id: String,
    pub digest: String,
    /// For a correction, the amendment the receiver held before it; zero is the original text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub corrects: Option<u64>,
}

pub type Targets = std::collections::BTreeMap<String, Vec<Message>>;

#[derive(Clone, Deserialize, Serialize)]
pub struct Delivery {
    pub id: String,
    pub session: String,
    pub provider_session: String,
    /// The overlord host name that typed it; absence is the controller's own host.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub host: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<String>,
    pub thread: String,
    pub generation: u64,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hook: bool,
    /// The request log's last sequence when the claim committed; absent on earlier attempts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub log: Option<u64>,
    pub messages: Vec<Message>,
}

#[derive(Clone, Serialize)]
pub struct Attempt {
    #[serde(flatten)]
    pub delivery: Delivery,
    pub sent_at: String,
    pub seen_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub problem: Option<String>,
}

#[derive(Clone, Deserialize, Serialize)]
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refusal: Option<Refusal>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub missed: Vec<Message>,
}

#[derive(Clone, Deserialize, Serialize)]
pub struct PendingMessage {
    pub id: String,
    pub actor: String,
    pub recorded_at: String,
    pub body: String,
    pub digest: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub amended_at: Option<String>,
}

#[derive(Clone, Serialize)]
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

#[derive(Default, Serialize)]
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
