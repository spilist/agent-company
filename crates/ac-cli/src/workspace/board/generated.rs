// Generated from journal/spec/Board.lean.
use crate::journal::generated::Phase;
use crate::workspace::types::{Attention, Level};

/// Work that no longer changes: accepted by its consumer or cancelled.
pub fn finished(phase: Phase) -> bool {
    matches!(phase, Phase::Accepted | Phase::Cancelled)
}

/// A goal is closed once it has work and all of it is finished.
pub fn goal_closed(work: &[Phase]) -> bool {
    !work.is_empty() && work.iter().all(|phase| finished(*phase))
}

/// An interpretation stands while the conversation's basis is the one it read and every journal
/// entry about the work it concerns was recorded before it; times are milliseconds and `None` is
/// a time that could not be read.
pub fn frame_current(basis: bool, frame: Option<u64>, entries: &[Option<u64>]) -> bool {
    basis
        && frame.is_some_and(|recorded| {
            entries
                .iter()
                .all(|entry| entry.is_some_and(|entry| entry < recorded))
        })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Asking {
    Answered,
    Superseded,
    Stale,
    Waiting,
    Yours,
}

#[rustfmt::skip]
pub fn asking(answered: bool, superseded: bool, current: bool, mine: bool) -> Asking {
    match (answered, superseded, current, mine) {
        (false, false, false, false) => Asking::Stale,
        (false, false, false, true) => Asking::Stale,
        (false, false, true, false) => Asking::Waiting,
        (false, false, true, true) => Asking::Yours,
        (false, true, false, false) => Asking::Superseded,
        (false, true, false, true) => Asking::Superseded,
        (false, true, true, false) => Asking::Superseded,
        (false, true, true, true) => Asking::Superseded,
        (true, false, false, false) => Asking::Answered,
        (true, false, false, true) => Asking::Answered,
        (true, false, true, false) => Asking::Answered,
        (true, false, true, true) => Asking::Answered,
        (true, true, false, false) => Asking::Answered,
        (true, true, false, true) => Asking::Answered,
        (true, true, true, false) => Asking::Answered,
        (true, true, true, true) => Asking::Answered,
    }
}

/// What a conversation shows as its standing on the board.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    YourDecision,
    YourAssessment,
    QuestionStale,
    NewInput,
    KnowledgeStale,
    NeedsOwner,
    YourAttention,
    CommanderAttention,
    MainToResolve,
    Awaiting,
    Conversation,
    Work(Phase),
}

impl Status {
    pub fn name(self) -> &'static str {
        match self {
            Self::YourDecision => "your_decision",
            Self::YourAssessment => "your_assessment",
            Self::QuestionStale => "question_stale",
            Self::NewInput => "new_input",
            Self::KnowledgeStale => "knowledge_stale",
            Self::NeedsOwner => "needs_owner",
            Self::YourAttention => "your_attention",
            Self::CommanderAttention => "commander_attention",
            Self::MainToResolve => "main_to_resolve",
            Self::Awaiting => "awaiting",
            Self::Conversation => "conversation",
            Self::Work(_) => "work",
        }
    }
    /// The words a standing is shown with; work the commander has spoken on is marked as work.
    #[rustfmt::skip]
    pub fn label(self, spoken: bool) -> &'static str {
        match (self, spoken) {
            (Self::YourDecision, _) => "Your decision",
            (Self::YourAssessment, _) => "Your assessment",
            (Self::QuestionStale, _) => "Question needs updating",
            (Self::NewInput, _) => "New input to consider",
            (Self::KnowledgeStale, _) => "Knowledge needs review",
            (Self::NeedsOwner, _) => "Needs an owner",
            (Self::YourAttention, _) => "Your attention",
            (Self::CommanderAttention, _) => "Commander attention",
            (Self::MainToResolve, _) => "Main to resolve",
            (Self::Awaiting, _) => "Awaiting a response",
            (Self::Conversation, _) => "Conversation",
            (Self::Work(Phase::Ready), false) => "Ready for pickup",
            (Self::Work(Phase::Ready), true) => "Work · Ready for pickup",
            (Self::Work(Phase::Running), false) => "In progress",
            (Self::Work(Phase::Running), true) => "Work · In progress",
            (Self::Work(Phase::Waiting), false) => "Waiting on a condition",
            (Self::Work(Phase::Waiting), true) => "Work · Waiting on a condition",
            (Self::Work(Phase::Reported), false) => "Needs consumer assessment",
            (Self::Work(Phase::Reported), true) => "Work · Needs consumer assessment",
            (Self::Work(Phase::Accepted), false) => "Complete",
            (Self::Work(Phase::Accepted), true) => "Work · Complete",
            (Self::Work(Phase::Cancelled), false) => "Cancelled",
            (Self::Work(Phase::Cancelled), true) => "Work · Cancelled",
        }
    }
}

/// The facts a conversation's standing is read from, for the one looking at it.
pub struct Thread {
    pub asked: bool,
    pub consumer: bool,
    pub outdated: bool,
    pub framed: bool,
    pub current: bool,
    pub raised: Attention,
    pub published: bool,
    pub verified: bool,
    pub phase: Option<Phase>,
    pub owned: bool,
    pub commander: bool,
    pub pending: bool,
}

/// The words a task's phase is shown with.
#[rustfmt::skip]
pub fn phase_label(phase: Phase) -> &'static str {
    match phase {
        Phase::Ready => "Ready for pickup",
        Phase::Running => "In progress",
        Phase::Waiting => "Waiting on a condition",
        Phase::Reported => "Needs consumer assessment",
        Phase::Accepted => "Complete",
        Phase::Cancelled => "Cancelled",
    }
}

/// What an interpretation names: its conversation's target, its links, and what that conversation
/// was interpreted into; `interpretations` pairs a conversation with what was made from it.
#[rustfmt::skip]
pub fn named(thread: &str, target: Option<&str>, links: &[&str], interpretations: &[(&str, &str)]) -> Vec<String> {
    target.into_iter()
        .chain(links.iter().copied())
        .chain(interpretations.iter().filter(|(of, _)| *of == thread).map(|(_, object)| *object))
        .map(str::to_owned)
        .collect()
}

/// What an interpretation concerns: what it names, each named task's mission, and each named
/// mission's tasks; `journal` pairs each task with its mission.
#[rustfmt::skip]
pub fn concerned(names: &[String], journal: &[(&str, &str)]) -> Vec<String> {
    let touched = |id: &str| names.iter().any(|name| name == id);
    names.iter().cloned()
        .chain(journal.iter().filter(|(task, mission)| touched(task) || touched(mission))
            .flat_map(|(task, mission)| [(*task).to_owned(), (*mission).to_owned()]))
        .collect()
}

fn assessing(thread: &Thread) -> bool {
    thread.phase == Some(Phase::Reported) && thread.consumer
}

pub fn status(thread: &Thread) -> Status {
    if thread.asked {
        return Status::YourDecision;
    }
    if assessing(thread) {
        return Status::YourAssessment;
    }
    if thread.outdated {
        return Status::QuestionStale;
    }
    if thread.framed && !thread.current {
        return Status::NewInput;
    }
    if thread.published && !thread.verified {
        return Status::KnowledgeStale;
    }
    if let Some(phase) = thread.phase.filter(|phase| finished(*phase)) {
        return Status::Work(phase);
    }
    if !thread.owned {
        return Status::NeedsOwner;
    }
    if thread.framed {
        match thread.raised {
            Attention::Commander if thread.commander => return Status::YourAttention,
            Attention::Commander => return Status::CommanderAttention,
            Attention::Main => return Status::MainToResolve,
            Attention::Owner | Attention::None => (),
        }
    }
    match thread.phase {
        Some(phase) => Status::Work(phase),
        None if thread.pending => Status::Awaiting,
        None => Status::Conversation,
    }
}

/// Whether the conversation is counted among those that need the viewer.
pub fn needs_me(thread: &Thread) -> bool {
    let raised = match thread.raised {
        Attention::Commander => true,
        Attention::Owner | Attention::Main | Attention::None => false,
    };
    thread.asked || (thread.commander && thread.framed && raised) || assessing(thread)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Mark {
    Uncovered,
    Recent,
    Covered,
}

/// How a message stands against the counts of messages the adopted knowledge and the latest
/// interpretation read; `index` is its place in its conversation from zero.
pub fn mark(adopted: Option<u64>, interpreted: Option<u64>, index: u64) -> Mark {
    if adopted.is_some_and(|count| count <= index) {
        Mark::Uncovered
    } else if interpreted.is_some_and(|count| count <= index) {
        Mark::Recent
    } else {
        Mark::Covered
    }
}

/// The order standing conditions are listed in; lower comes first.
pub fn urgency(level: Level) -> u8 {
    match level {
        Level::Ok => 2,
        Level::Attention => 0,
        Level::Unknown => 1,
    }
}
