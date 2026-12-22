pub use super::generated::{Capability, Command};

mod question;
use crate::journal::{Journal, Source};
use serde::{Deserialize, Serialize};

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
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Authority {
    Commander,
    Grant { id: String },
    Commission { id: String, generation: u64 },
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Attention {
    Owner,
    Main,
    Commander,
    None,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct Frame {
    pub id: String,
    pub thread: String,
    pub actor: String,
    pub basis: super::wiki::Basis,
    pub title: String,
    pub summary: String,
    pub next: String,
    pub attention: Attention,
    pub links: Vec<Target>,
    pub evidence: Vec<crate::journal::Evidence>,
    pub recorded_at: String,
}

pub use super::vault::question_secret::QuestionSecret;
use super::vault::question_secret::is_zero;
pub use question::QuestionSubject;

#[derive(Debug, Deserialize, Serialize)]
pub struct Question {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub about: Option<QuestionSubject>,
    pub id: String,
    pub thread: String,
    pub actor: String,
    pub basis: super::wiki::Basis,
    pub response_basis: super::wiki::Basis,
    pub body: String,
    pub options: Vec<String>,
    pub respondent: String,
    pub affects: Vec<Target>,
    pub supersedes: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub alongside: bool,
    pub recorded_at: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub grounds: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub images: Vec<String>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub evidence_html: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub steps: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub secret: Option<QuestionSecret>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub withdrawal: Option<Withdrawal>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recognition: Option<Recognition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tailscale: Option<super::tailscale::Effect>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tailscale_approval_digest: Option<String>,
}

#[derive(Debug, Deserialize, Serialize)]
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

#[derive(Debug, Deserialize, Serialize)]
pub struct Withdrawal {
    pub actor: String,
    pub reason: String,
    pub recorded_at: String,
}

#[derive(Debug, Serialize)]
pub struct QuestionView {
    #[serde(flatten)]
    pub question: Question,
    pub answer: Option<String>,
    pub superseded_by: Option<String>,
    pub current: bool,
    pub state: super::board::generated::Asking,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub body_html: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub grounds_html: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub evidence_present: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub secret_revealed: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub secret_shown: bool,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub secret_recoveries: u32,
}

/// How a standing condition reads: nothing to do, something a person or an owner should look
/// at, or not known.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Level {
    Ok,
    Attention,
    Unknown,
}

impl Level {
    pub fn name(self) -> &'static str {
        match self {
            Self::Ok => "ok",
            Self::Attention => "attention",
            Self::Unknown => "unknown",
        }
    }
    pub fn named(name: &str) -> Self {
        match name {
            "ok" => Self::Ok,
            "attention" => Self::Attention,
            _ => Self::Unknown,
        }
    }
}

#[derive(Debug, Clone, Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Reading {
    pub subject: String,
    pub level: Level,
    pub summary: String,
}

#[derive(Debug, Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReadingEdit {
    pub reporter: String,
    // Null identifies the first report. A missing version is a malformed edit.
    #[serde(deserialize_with = "serde::Deserialize::deserialize")]
    pub report_sequence: Option<u64>,
    pub present: bool,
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
    pub occurrence: Option<super::duty::Occurrence>,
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

#[derive(Debug, Clone, Serialize)]
pub struct ConversationBasis {
    pub coverage: super::wiki::Coverage,
    pub basis: super::wiki::Basis,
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
    pub amended: Option<super::amendments::Amended>,
    /// How the message stands against the adopted knowledge and the latest interpretation.
    pub mark: super::board::generated::Mark,
    /// Present only when the server recorded the author as main when the original was written.
    /// Absence means not main or unknown (older records); amendments never change it.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub main_at_write: bool,
}

/// The boldest daily retro: its thread, window and next-time proposal.
#[derive(Debug, Serialize)]
pub struct RetroLatest {
    pub id: String,
    pub thread: String,
    pub window_start: String,
    pub window_end: String,
    pub next_proposal: String,
}

/// The daily retro schedule and the latest retro it produced.
#[derive(Debug, Serialize)]
pub struct Retro {
    /// The KST clock time as `HH:MM`, for example `09:00`.
    pub time_kst: String,
    /// The period in hours between retros.
    pub period_hours: u64,
    pub latest: Option<RetroLatest>,
}

#[derive(Debug, Serialize)]
pub struct SeatStatus {
    pub automatic_queue: bool,
    pub(crate) machines: Vec<super::worker::machines::Machine>,
    pub enabled: bool,
    pub skip: Vec<String>,
    /// Skip entries naming a machine that no reading or roster knows, so they skip nothing.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub unknown_skip: Vec<String>,
    pub version: u64,
    pub reason: Option<String>,
}

/// The open-goal WIP limit and how many goals are now open.
#[derive(Debug, Serialize)]
pub struct Wip {
    /// The commander-set maximum number of goals that may stay open.
    pub max_open_goals: u64,
    /// How many goals are currently not closed.
    pub open_goals: u64,
    /// Whether a new goal is now refused until one closes or the limit rises.
    pub full: bool,
}

#[derive(Default, Serialize)]
pub struct History {
    pub work_sources: Vec<serde_json::Value>,
    pub owed_replies: Vec<super::owed::OwedReply>,
    pub promises: Vec<super::promises::Promise>,
    pub message_outcomes: Vec<super::promises::MessageOutcome>,
    pub message_partitions: Vec<super::partition::Partition>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub terminal: Option<super::store::terminal::Terminal>,
}

#[derive(Serialize)]
pub struct View {
    #[serde(skip)]
    pub screen_progress: Option<super::store::ScreenProgress>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub task: Option<String>,
    #[serde(flatten)]
    pub history: Option<History>,
    pub schema: &'static str,
    pub actor: Option<String>,
    pub journal: Journal,
    pub sessions: Vec<Session>,
    pub grants: Vec<GrantView>,
    pub commissions: Vec<CommissionView>,
    pub frames: Vec<Frame>,
    pub questions: Vec<QuestionView>,
    /// The questions waiting for the viewer's decision, longest waiting first.
    pub decisions: Vec<super::board::Decision>,
    pub commander_pending: usize,
    pub waiting: Vec<super::board::Wait>,
    pub interpretations: Vec<serde_json::Value>,
    pub threads: Vec<super::board::ThreadView>,
    /// Each mission as a goal, closed once all of its work is finished.
    pub goals: Vec<super::board::Goal>,
    /// The whiteboards of level 0 and which conversation is on which.
    pub boards: super::board::Boards,
    /// Every main address, listed from what exists.
    pub links: Vec<super::links::Link>,
    /// The repositories of the company and what this host reads of each checkout.
    pub repositories: Vec<super::repositories::Shown>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next: Option<super::worker::next::NextWork>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub uncovered: Option<super::worker::next::Uncovered>,
    /// Worker statistics from the journal records, for the company index.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stats: Option<super::stats::Stats>,
    pub schedules: Vec<super::schedule::ScheduleView>,
    pub comments: Vec<Comment>,
    pub wiki: super::wiki::Wiki,
    pub delivery: super::delivery::Projection,
    /// What the viewer wrote and has not sent; nobody else is shown it.
    pub drafts: Vec<super::drafts::Draft>,
    pub conditions: Vec<Condition>,
    /// Latest committed observe by this viewer, even if every subject was retracted.
    pub own_report_sequence: Option<u64>,
    pub occurrences: super::duty::Count,
    /// Where an occurrence without an owner, and a reporter's outage, are raised.
    pub main_conversation: Option<String>,
    /// The open-goal WIP limit and the current open count.
    pub wip: Wip,
    /// The bounded facts the commander's home shows and `look` reads from the same object.
    pub home: super::board::Home,
    /// Idle workers offered independent work, held work with grounds, and idle time.
    pub idle_offer: super::idle_offer::IdleOffer,
    /// The daily retro schedule and the latest retro on the board.
    pub retro: Retro,
    pub seat: SeatStatus,
    /// The returning main's one-place briefing: valid, superseded and uncertain
    /// commander instructions, with open work, promises and waiting reports.
    pub main_brief: super::brief::Brief,
    /// The registered notification device count, or unknown when the device
    /// store is unreadable. A read never creates the file.
    pub push_devices: Option<u32>,
    pub push_decisions: Option<u32>,
    pub push_delivery: Option<serde_json::Value>,
    /// Installed state-build timing (one metric, live board only).
    pub perf: super::perf::Perf,
    /// The installed build, stated apart from acceptance.
    pub installed: Option<super::perf::Installed>,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct WorkerLimit {
    pub kind: String,
    pub after_seq: u64,
    pub failed_at: u64,
    pub finished_at: u64,
    pub retry_after_ms: Option<u64>,
    pub provider_session: String,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct WorkerIdle {
    pub provider_session: String,
    pub finished_at: u64,
    pub stage: super::worker::generated::Idle,
}
