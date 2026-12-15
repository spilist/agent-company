use super::generated;
use crate::workspace::types::Thread;
use serde::Serialize;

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
    pub interpretation: Option<Interpretation>,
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
    pub met: u64,
    pub dropped: u64,
    pub untouched: bool,
    pub work: Vec<GoalWork>,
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
    pub undecided: bool,
    /// The task's numbered completion conditions, each drawn as one square.
    pub conditions: Vec<GoalCondition>,
    /// Why ready work is not offered although the journal keeps it ready (Lean `workLabel`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub start: Option<StartHold>,
}

/// A ready task a new start would refuse: the holder `resume::already_held` finds in the slot or
/// peer ledgers, or ledgers that could not be read. Every reader shows the same grounds and next action.
#[derive(Debug, Serialize)]
pub struct StartHold {
    /// `slot`, `peer` or `unread`.
    pub kind: &'static str,
    pub by: String,
    #[serde(skip)]
    pub who: String,
    pub grounds: String,
    pub next: String,
}

impl StartHold {
    pub fn unread(error: &str) -> Self {
        Self {
            kind: "unread",
            by: "기록 없음".to_owned(),
            who: String::new(),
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

#[derive(Debug, Serialize)]
pub struct NoArea {
    pub goals: u64,
    pub threads: u64,
}

#[derive(Debug, Serialize)]
pub struct Boards {
    pub list: Vec<Whiteboard>,
    pub no_area: NoArea,
}
