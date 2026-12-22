use crate::{
    journal::{Evidence, Expected},
    workspace::types::Authority,
};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Coverage {
    pub last_message: Option<String>,
    pub count: u64,
    pub digest: String,
}
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct TaskBasis {
    pub expected: Expected,
    pub report: Option<String>,
}
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Basis {
    pub context_revision: u64,
    pub coverage: Coverage,
    pub previous: Option<String>,
    pub task: Option<TaskBasis>,
    pub mission_revision: Option<u64>,
}
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Critique {
    pub required: u8,
    pub reason: String,
    pub exception: Option<String>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    Pass,
    Block,
    Defer,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Decision {
    ActBeforeShip,
    BundleAnyway,
    OverWorry,
    ValidButDefer,
}
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Finding {
    pub id: String,
    pub description: String,
    pub evidence: Vec<Evidence>,
}
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Disposition {
    pub finding: String,
    pub decision: Decision,
    pub reason: String,
    pub resolution: Vec<Evidence>,
}
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Review {
    pub digest: String,
    pub basis: Basis,
    pub context: String,
    pub lens: String,
    pub evidence: Vec<Evidence>,
    pub verdict: Verdict,
    pub complete: bool,
    pub available: bool,
    pub unread: String,
    pub findings: Vec<Finding>,
    /// The exact full commit object ID reviewed, when the proposal names a report commit.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub commit: Option<String>,
    /// The unique receipt pointer for this review, when one was saved. Missing means unknown, not a pass.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub receipt: Option<String>,
}
#[derive(Debug, Deserialize, Serialize)]
pub struct RecordedReview {
    pub id: String,
    pub proposal: String,
    pub recorder: String,
    pub provenance: String,
    pub recorded_at: String,
    #[serde(default)]
    pub dispositions: Vec<Disposition>,
    #[serde(default)]
    pub disposition_history: Vec<DispositionRecord>,
    #[serde(flatten)]
    pub review: Review,
}
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct DispositionRecord {
    pub id: String,
    pub review: String,
    pub actor: String,
    pub recorded_at: String,
    pub dispositions: Vec<Disposition>,
}
#[derive(Debug, Deserialize, Serialize)]
pub struct Proposal {
    pub id: String,
    #[serde(alias = "task")]
    pub thread: String,
    pub basis: Option<Basis>,
    pub critique: Option<Critique>,
    #[serde(default)]
    pub author_context: String,
    pub actor: String,
    pub title: String,
    pub content: String,
    pub digest: String,
    pub recorded_at: String,
    /// The task was not yet accepted when this was proposed; earlier proposals needed acceptance.
    #[serde(default)]
    pub progress: bool,
}
#[derive(Debug, Deserialize, Serialize)]
pub struct Publication {
    pub id: String,
    #[serde(alias = "task")]
    pub thread: String,
    pub proposal: String,
    pub basis: Option<Basis>,
    pub authority: Option<Authority>,
    pub title: String,
    pub path: String,
    pub digest: String,
    pub publisher: String,
    pub prepared_at: String,
    #[serde(default)]
    pub progress: bool,
}
#[derive(Clone, Debug, Serialize)]
pub struct DecisionMade {
    pub thread: String,
    pub question: String,
    pub question_body: String,
    pub answer: String,
    pub answer_body: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct Raised {
    pub thread: String,
    pub kind: String,
    pub reference: String,
}

#[derive(Debug, Serialize)]
pub struct Owed {
    pub thread: String,
    pub task: Option<String>,
    pub owner: String,
    pub label: String,
    pub needs_new_proposal: bool,
}

#[derive(Serialize)]
pub struct ProposalView {
    #[serde(flatten)]
    pub proposal: Proposal,
    pub current: bool,
    pub review_ready: bool,
    /// The words the proposal and its required critique are shown with.
    pub status: String,
    pub critique_status: String,
    pub reviews_digest: String,
    pub reviews: Vec<RecordedReview>,
    pub html: String,
    pub decisions: Vec<DecisionMade>,
    pub raised: Vec<Raised>,
}
#[derive(Serialize)]
pub struct PublicationView {
    #[serde(flatten)]
    pub publication: Publication,
    pub state: String,
    pub resolved_at: Option<String>,
    pub problem: Option<String>,
    pub head: bool,
    pub current: bool,
    /// The words the adopted conclusion is shown with.
    pub status: String,
    pub observation: String,
    pub html: Option<String>,
    pub decisions: Vec<DecisionMade>,
    pub raised: Vec<Raised>,
}
#[derive(Serialize)]
pub struct Wiki {
    pub proposals: Vec<ProposalView>,
    pub publications: Vec<PublicationView>,
    pub owed: Vec<Owed>,
    pub decisions_made: Vec<DecisionMade>,
    pub report_reviews: Vec<ReportReview>,
}
/// The review status a report card shows for that report's own commit.
#[derive(Serialize)]
pub struct ReportReview {
    pub task: String,
    pub report: String,
    pub status: crate::workspace::board::generated::ReviewStatus,
    pub receipt: Option<String>,
}
