use serde::Serialize;

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Move {
    pub id: String,
    pub thread: String,
    pub by: String,
    pub at: String,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Hold {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub by: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub question: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub respondent: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub answer: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub state: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub thread: Option<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct CheckItem {
    pub task: String,
    pub state: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub since: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hold: Option<Hold>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub comment: Option<Move>,
    /// The task is current but no longer as this row sampled it, so `next` is past advice.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub changed: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct GoalCheck {
    pub state: &'static str,
    pub at: Option<String>,
    pub age_seconds: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub changed_open: Option<u64>,
    pub watching: u64,
    pub stalled: u64,
    pub unrouted: u64,
    pub paused: u64,
    pub waiting: u64,
    pub unconfirmed: u64,
    pub recovered: u64,
    pub commented: u64,
    pub silent: u64,
    pub oldest_since: Option<String>,
    pub moved: Option<Move>,
    pub items: Vec<CheckItem>,
}

pub(super) const LATE_AFTER: u64 = 1800;
