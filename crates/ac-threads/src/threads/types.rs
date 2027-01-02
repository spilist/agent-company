pub use super::{
    command_generated::Command,
    generated::{Capability, Idle},
};
pub use fields::*;

mod fields;
pub mod question;
use super::wiki::types::{Basis, Coverage};
use crate::journal::Source;
use ac_agents::Result;
use serde::{Deserialize, Serialize};

pub fn nonblank(value: &str, field: &str) -> Result<()> {
    if value.trim().is_empty() || value.len() > 65536 {
        return Err(format!("{field} must contain 1 to 65536 bytes of nonblank text").into());
    }
    Ok(())
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    pub key: String,
    pub actor: String,
    /// The registered session on whose behalf the administration key acts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub acting: Option<String>,
    pub command: Command,
}

impl Request {
    pub fn comment(key: String, actor: &str, thread: &str, body: &str) -> Self {
        Self {
            key,
            actor: actor.into(),
            acting: None,
            command: Command::Comment {
                thread: thread.into(),
                body: body.into(),
                images: None,
                image_releases: None,
                in_reply_to: None,
                request_reply: None,
                reply_digest: None,
                wake_key: None,
                opinion_only: None,
                landing_review: None,
                handover: None,
                outcome: None,
                reason: None,
                report: None,
            },
        }
    }
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ClientRequest {
    pub key: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub acting: Option<String>,
    pub command: Command,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct Session {
    pub id: String,
    pub engine: String,
    pub provider_session: String,
    pub label: String,
    pub registered_at: String,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Grant {
    pub id: String,
    pub issuer: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub acting: Option<String>,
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
pub struct Commission {
    pub id: String,
    pub role: String,
    pub sessions: Vec<String>,
    pub scope: Scope,
    pub capabilities: Vec<Capability>,
    pub source: Source,
    pub reason: String,
    pub issuer: String,
    pub recorded_at: String,
}

#[derive(Debug, Serialize)]
pub struct CommissionView {
    #[serde(flatten)]
    pub commission: Commission,
    pub generation: u64,
    pub session: Option<String>,
    pub revoked_at: Option<String>,
    pub revocation_reason: Option<String>,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct Frame {
    pub id: String,
    pub thread: String,
    pub actor: String,
    pub basis: Basis,
    pub title: String,
    pub summary: String,
    pub next: String,
    pub attention: Attention,
    pub links: Vec<Target>,
    pub evidence: Vec<crate::journal::Evidence>,
    pub recorded_at: String,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Question {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub about: Option<QuestionSubject>,
    pub id: String,
    pub thread: String,
    pub actor: String,
    pub basis: Basis,
    pub response_basis: Basis,
    pub body: String,
    pub options: Vec<String>,
    pub respondent: String,
    pub affects: Vec<Target>,
    pub supersedes: Option<String>,
    pub recorded_at: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub grounds: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub rule_changes: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub images: Vec<String>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub evidence_html: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub withdrawal: Option<Withdrawal>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recognition: Option<Recognition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tailscale: Option<question::Effect>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tailscale_approval_digest: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Recognition {
    pub key: String,
    pub actor: String,
    pub choice: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rationale: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reviewed: Option<Vec<String>>,
    #[serde(default, skip_serializing)]
    pub status_comment: Option<String>,
    pub digest: String,
    pub recorded_at: String,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Withdrawal {
    pub actor: String,
    pub reason: String,
    pub recorded_at: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct QuestionView {
    #[serde(flatten)]
    pub question: Question,
    pub answer: Option<String>,
    pub superseded_by: Option<String>,
    pub current: bool,
    pub state: super::generated::Asking,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub grounds_html: String,
    #[serde(flatten)]
    pub rules: question::RuleView,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub evidence_present: bool,
}

/// The open occurrence beside a condition: its own, or its silent reporter's outage.
#[derive(Debug, Serialize)]
pub struct Occurrence {
    pub id: i64,
    pub key: String,
    pub kind: String,
    pub cause: String,
    pub began_at: String,
    /// `owner`, `main` or `waiting`.
    pub placement: &'static str,
    /// The words the board shows.
    pub state: String,
    pub told: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct Condition {
    pub session: String,
    pub subject: String,
    pub level: Level,
    pub reported: Level,
    pub stale: bool,
    pub summary: String,
    pub since: String,
    pub observed_at: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub report_sequence: Option<u64>,
    pub valid_seconds: u64,
    /// The open occurrence of this condition, or of its silent reporter's outage.
    pub occurrence: Option<Occurrence>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Thread<C = ConversationBasis> {
    pub id: String,
    pub target: Target,
    pub revision: u64,
    pub generation: u64,
    pub session: Option<String>,
    pub route_role: Option<String>,
    /// Seconds automated input waits here before it may start a turn; zero starts one at once.
    pub hold_seconds: u64,
    #[serde(flatten)]
    pub context: C,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct ConversationBasis {
    pub coverage: Coverage,
    pub basis: Basis,
}

/// The latest amendment of a message: the page shows `body` in the message's place, `original`
/// behind it, and a receiver holds `sequence` once it was given this text.
#[derive(Debug, Serialize)]
pub struct Amended {
    pub id: String,
    pub at: String,
    pub digest: String,
    pub original: String,
    pub sequence: u64,
    #[serde(skip)]
    pub body: String,
}

#[derive(Serialize)]
pub struct Comment {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub relay: Option<serde_json::Value>,
    pub sequence: i64,
    pub id: String,
    pub thread: String,
    pub actor: String,
    pub body: String,
    pub recorded_at: String,
    pub source: Source,
    pub acknowledged_by: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retro_omitted: Option<serde_json::Value>,
    pub images: Vec<serde_json::Value>,
    #[serde(skip)]
    pub source_kind: String,
    /// Present only on landing review records; `main_at_write` says whether main wrote one.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub landing_review: bool,
    /// The work report this message answers, when it was written on a report card.
    pub report: Option<String>,
    /// That report's commit as recorded when this message was written.
    pub report_commit: Option<String>,
    /// The latest amendment, when the author corrected the message; `body` is then its text.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub amended: Option<Amended>,
    /// How the message stands against the adopted knowledge and the latest interpretation.
    pub mark: super::generated::Mark,
    /// Present only when the server recorded the author as main when the original was written.
    /// Absence means not main or unknown (older records); amendments never change it.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub main_at_write: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub stand_in_at_write: bool,
}
