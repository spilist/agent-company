use super::generated;
use crate::board::types::Thread;
use crate::journal::types::{Outcome, Verdict};
use serde::Serialize;
use serde_json::Value;

/// A conversation's standing for the one looking at it.
#[derive(Debug, Serialize)]
pub struct Status {
    pub state: String,
    pub label: String,
    pub needs_me: bool,
    /// Needs the viewer without holding a question for them; level 0 lists it beside the decisions.
    pub also_needs_me: bool,
}

/// A question waiting for the viewer's decision, as level 0 lists it first.
#[derive(Debug, Serialize)]
pub struct Decision {
    pub question: String,
    pub thread: String,
    /// The mission the question's conversation is about, directly or through its task.
    pub goal: Option<String>,
    /// The repository its task runs in, or else that of its goal; none for a question about main,
    /// a session or a document.
    pub repository: Option<String>,
}

/// The interpretation a conversation is read by, and whether it still stands.
#[derive(Debug, Serialize)]
pub struct Interpretation {
    pub frame: String,
    pub current: bool,
}

#[derive(Debug, Serialize)]
pub struct ThreadView {
    #[serde(flatten)]
    pub thread: Thread,
    pub status: Status,
    pub opened_by_commander: bool,
    pub latest_sequence: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub done: Option<bool>,
    pub interpretation: Option<Interpretation>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub connected: bool,
    /// The tasks `work` made from this conversation, each with its last take and result.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub derived: Vec<Derived>,
}

#[derive(Debug, Serialize)]
pub struct Goal {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub area: Option<super::placement::Placement>,
    pub mission: String,
    /// The repository the goal belongs to; a goal that names none belongs to the home repository.
    pub repository: String,
    pub title: String,
    pub closed: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub outcome: Option<crate::journal::GoalOutcome>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub awaiting_outcome: bool,
    pub work_key: String,
    pub met: u64,
    pub dropped: u64,
    pub untouched: bool,
    pub work: Vec<GoalWork>,
    /// What the home reads about the goal at a glance (`pulse`), for every viewer alike.
    pub pulse: Pulse,
}

#[derive(Debug, Serialize)]
pub struct GoalWork {
    pub task: String,
    /// The repository a worker for this task starts in.
    pub repository: String,
    pub title: String,
    pub judge: String,
    pub phase: crate::journal::generated::Phase,
    pub label: String,
    pub standing: String,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub queued: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub held: bool,
    pub undecided: bool,
    #[serde(skip)]
    pub live_undecided: bool,
    /// The task's numbered completion conditions, each drawn as one square.
    pub conditions: Vec<GoalCondition>,
    /// The consumer's dated acceptance of the report the task stands on (Lean `datesAcceptance`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub accepted: Option<Acceptance>,
    /// When the current turn began (Lean `turnSince`); none for finished or undated work.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub since: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dated_by: Option<generated::Since>,
    #[serde(skip)]
    pub stopped: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub asked: Option<PendingAnswer>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub why: Option<String>,
    /// Why ready work is not offered although the journal keeps it ready (Lean `workLabel`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub start: Option<StartHold>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub resumes_by: Option<crate::journal::prerequisites::By>,
    #[serde(skip)]
    pub resumer: Option<Option<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub holder: Option<Holder>,
}

/// A ready task a new start would refuse: the holder `resume::already_held` finds in the slot or
/// peer ledgers, or ledgers that could not be read. Every reader shows the same grounds and next action.
#[derive(Debug, Clone, Serialize)]
pub struct StartHold {
    /// `slot`, `peer` or `unread`.
    pub kind: &'static str,
    pub by: String,
    #[serde(skip)]
    pub who: String,
    #[serde(skip)]
    pub since: Option<String>,
    pub grounds: String,
    pub next: String,
}

impl StartHold {
    pub fn unread(error: &str) -> Self {
        Self {
            kind: "unread",
            by: "기록 없음".to_owned(),
            who: String::new(),
            since: None,
            grounds: format!("start holdings unread: {error}"),
            next: "the next read retries; if it persists, main checks ac slot list and the peer ledger"
                .to_owned(),
        }
    }
}

#[derive(Debug, Serialize)]
pub struct GoalCondition {
    pub text: String,
    pub square: generated::Square,
}

/// One whiteboard of level 0: a goal's, an area's, or the one for everything else.
#[derive(Debug, Serialize)]
pub struct Whiteboard {
    /// `mission:ID`, `area:REPOSITORY:ID` or `other`; the page's address of the board.
    pub key: String,
    pub kind: &'static str,
    /// The repository the board is drawn under; the board of everything else belongs to the company.
    pub repository: Option<String>,
    pub title: String,
    pub threads: Vec<String>,
    pub goals: Vec<String>,
    /// The standing checks that belong here.
    pub readings: Vec<String>,
}

#[derive(Debug, Default, Serialize)]
pub struct NoArea {
    pub goals: u64,
    pub threads: u64,
}

#[derive(Debug, Default, Serialize)]
pub struct Boards {
    pub list: Vec<Whiteboard>,
    pub no_area: NoArea,
}

#[derive(Debug, Clone, Serialize)]
pub struct Acceptance {
    pub at: String,
    pub by: String,
}

/// A goal on the home: how much is done of all its uncancelled work, a linked accepted result and,
/// oldest turn first, whose turn each unfinished task is (Lean `pulseTurn`, `turnSince`,
/// `pulseShown`). Counts are states, not a rate; installation is not recorded per task.
#[derive(Debug, Default, Serialize)]
pub struct Pulse {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub pending_answers: Vec<PendingAnswer>,
    /// Accepted tasks (Lean `met`) of all uncancelled ones (`total`); a state, never a rate.
    pub met: u64,
    pub total: u64,
    /// The first acceptance in Lean `acceptedRank` order: dated before undated, newer first.
    pub last: Option<PulseResult>,
    /// Only complete acceptance dates establish recency.
    pub latest_known: bool,
    pub turns: Vec<PulseTurn>,
    /// Unfinished tasks beyond the shown turns.
    pub more: u64,
}

#[derive(Debug, Serialize)]
pub struct PendingAnswer {
    pub who: String,
    pub thread: String,
    pub question: String,
}

impl PendingAnswer {
    pub(crate) fn of(question: &crate::board::types::Question) -> Self {
        Self {
            who: question.respondent.clone(),
            thread: question.thread.clone(),
            question: question.id.clone(),
        }
    }
}

#[derive(Debug, Serialize)]
pub struct PulseResult {
    pub task: String,
    pub title: String,
    pub thread: Option<String>,
    /// None when the task is accepted but no acceptance of its current report dates it.
    pub at: Option<String>,
    pub by: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Holder {
    pub who: Option<String>,
    /// The session is a live main.
    pub main: bool,
    /// The session held the main commission and is no longer a live main (Lean `formerMain`).
    pub former: bool,
}

#[derive(Debug, Serialize)]
pub struct PulseTurn {
    pub task: String,
    pub title: String,
    /// The repository the task runs in, which may differ from its goal's.
    pub repository: String,
    pub thread: Option<String>,
    pub turn: generated::Turn,
    #[serde(flatten)]
    pub holder: Holder,
    pub next: generated::Next,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub step: Option<String>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub pickup: bool,
    /// The resume condition of a waiting task, as its latest report names it.
    pub why: Option<String>,
    pub since: Option<String>,
    /// Which record dates `since` (Lean `turnSince`).
    pub dated_by: generated::Since,
}

/// One task a `work` interpretation made from this conversation.
#[derive(Debug, Serialize)]
pub struct Derived {
    pub task: String,
    pub title: String,
    /// The task's current revision: requirements may have changed since the work was made.
    pub revision: u64,
    pub interpretation: Made,
    /// The task's standing as its goal shows it in the same snapshot.
    pub phase: crate::journal::generated::Phase,
    pub label: String,
    pub standing: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub since: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub why: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub accepted: Option<Acceptance>,
    /// The last take; none when nobody ever took the task.
    pub take: Option<Take>,
    /// The last report or wait; none when nothing came back.
    pub result: Option<Returned>,
}

/// The `work` interpretation: who made the task and how much of the conversation it had read.
/// `read_up_to` is the conversation's extent then, not the message the work came from.
#[derive(Debug, Serialize)]
pub struct Made {
    pub id: String,
    pub by: Option<String>,
    pub at: Option<String>,
    pub read_up_to: Value,
}

#[derive(Debug, Serialize)]
pub struct Take {
    pub sortie: String,
    /// The session that took it, as the journal records the take.
    pub by: String,
    pub at: String,
    /// The task revision it was taken against.
    pub revision: u64,
    /// Still the task's current sortie; rework, revision or cancellation ends it.
    pub current: bool,
}

#[derive(Debug, Serialize)]
pub struct Returned {
    pub report: String,
    /// The take this report or wait came from, which a later take does not replace.
    pub sortie: String,
    pub by: String,
    pub at: String,
    pub outcome: Outcome,
    pub commit: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gate: Option<crate::journal::types::GateStatus>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub resume_when: Option<String>,
    /// Still the report the task stands on.
    pub current: bool,
    /// The consumer's last verdict on this report.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub verdict: Option<Judged>,
}

#[derive(Debug, Serialize)]
pub struct Judged {
    pub verdict: Verdict,
    pub by: String,
    pub at: String,
}
