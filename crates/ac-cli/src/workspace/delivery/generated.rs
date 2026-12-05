// Generated from journal/spec/Delivery.lean.
pub const RULES: &str = "A new native attempt requires the intended authenticated identity and current routing. Before external I/O its state is uncertain. A claim replay never grants another submission. Submitted and uncertain attempts do not begin again. Only the intended session records receipt; stale routing acknowledges no messages. A deliberate retry of an uncertain attempt requires current routing, manage authority, and a recorded non-submission assertion. Provider acceptance, receiver receipt, work completion and knowledge incorporation are distinct.\n";

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    Pending,
    Uncertain,
    Submitted,
    Received,
    Stale,
    Retryable,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    Begin,
    Submit,
    Receive,
    Invalidate,
    Retry,
}

#[derive(Default)]
pub struct Facts {
    pub identity: bool,
    pub routed: bool,
    pub resolver: bool,
    pub not_submitted: bool,
}

#[rustfmt::skip]
pub fn step(phase: Phase, action: Action, facts: Facts) -> Option<Phase> {
    match (phase, action, facts.identity, facts.routed, facts.resolver, facts.not_submitted) {
        (Phase::Pending, Action::Begin, true, true, false, false) => Some(Phase::Uncertain),
        (Phase::Pending, Action::Begin, true, true, false, true) => Some(Phase::Uncertain),
        (Phase::Pending, Action::Begin, true, true, true, false) => Some(Phase::Uncertain),
        (Phase::Pending, Action::Begin, true, true, true, true) => Some(Phase::Uncertain),
        (Phase::Pending, Action::Invalidate, false, false, false, false) => Some(Phase::Stale),
        (Phase::Pending, Action::Invalidate, false, false, false, true) => Some(Phase::Stale),
        (Phase::Pending, Action::Invalidate, false, false, true, false) => Some(Phase::Stale),
        (Phase::Pending, Action::Invalidate, false, false, true, true) => Some(Phase::Stale),
        (Phase::Pending, Action::Invalidate, true, false, false, false) => Some(Phase::Stale),
        (Phase::Pending, Action::Invalidate, true, false, false, true) => Some(Phase::Stale),
        (Phase::Pending, Action::Invalidate, true, false, true, false) => Some(Phase::Stale),
        (Phase::Pending, Action::Invalidate, true, false, true, true) => Some(Phase::Stale),
        (Phase::Uncertain, Action::Submit, true, false, false, false) => Some(Phase::Submitted),
        (Phase::Uncertain, Action::Submit, true, false, false, true) => Some(Phase::Submitted),
        (Phase::Uncertain, Action::Submit, true, false, true, false) => Some(Phase::Submitted),
        (Phase::Uncertain, Action::Submit, true, false, true, true) => Some(Phase::Submitted),
        (Phase::Uncertain, Action::Submit, true, true, false, false) => Some(Phase::Submitted),
        (Phase::Uncertain, Action::Submit, true, true, false, true) => Some(Phase::Submitted),
        (Phase::Uncertain, Action::Submit, true, true, true, false) => Some(Phase::Submitted),
        (Phase::Uncertain, Action::Submit, true, true, true, true) => Some(Phase::Submitted),
        (Phase::Uncertain, Action::Receive, true, false, false, false) => Some(Phase::Stale),
        (Phase::Uncertain, Action::Receive, true, false, false, true) => Some(Phase::Stale),
        (Phase::Uncertain, Action::Receive, true, false, true, false) => Some(Phase::Stale),
        (Phase::Uncertain, Action::Receive, true, false, true, true) => Some(Phase::Stale),
        (Phase::Uncertain, Action::Receive, true, true, false, false) => Some(Phase::Received),
        (Phase::Uncertain, Action::Receive, true, true, false, true) => Some(Phase::Received),
        (Phase::Uncertain, Action::Receive, true, true, true, false) => Some(Phase::Received),
        (Phase::Uncertain, Action::Receive, true, true, true, true) => Some(Phase::Received),
        (Phase::Uncertain, Action::Invalidate, false, false, false, false) => Some(Phase::Stale),
        (Phase::Uncertain, Action::Invalidate, false, false, false, true) => Some(Phase::Stale),
        (Phase::Uncertain, Action::Invalidate, false, false, true, false) => Some(Phase::Stale),
        (Phase::Uncertain, Action::Invalidate, false, false, true, true) => Some(Phase::Stale),
        (Phase::Uncertain, Action::Invalidate, true, false, false, false) => Some(Phase::Stale),
        (Phase::Uncertain, Action::Invalidate, true, false, false, true) => Some(Phase::Stale),
        (Phase::Uncertain, Action::Invalidate, true, false, true, false) => Some(Phase::Stale),
        (Phase::Uncertain, Action::Invalidate, true, false, true, true) => Some(Phase::Stale),
        (Phase::Uncertain, Action::Retry, false, true, true, true) => Some(Phase::Retryable),
        (Phase::Uncertain, Action::Retry, true, true, true, true) => Some(Phase::Retryable),
        (Phase::Submitted, Action::Receive, true, false, false, false) => Some(Phase::Stale),
        (Phase::Submitted, Action::Receive, true, false, false, true) => Some(Phase::Stale),
        (Phase::Submitted, Action::Receive, true, false, true, false) => Some(Phase::Stale),
        (Phase::Submitted, Action::Receive, true, false, true, true) => Some(Phase::Stale),
        (Phase::Submitted, Action::Receive, true, true, false, false) => Some(Phase::Received),
        (Phase::Submitted, Action::Receive, true, true, false, true) => Some(Phase::Received),
        (Phase::Submitted, Action::Receive, true, true, true, false) => Some(Phase::Received),
        (Phase::Submitted, Action::Receive, true, true, true, true) => Some(Phase::Received),
        (Phase::Submitted, Action::Invalidate, false, false, false, false) => Some(Phase::Stale),
        (Phase::Submitted, Action::Invalidate, false, false, false, true) => Some(Phase::Stale),
        (Phase::Submitted, Action::Invalidate, false, false, true, false) => Some(Phase::Stale),
        (Phase::Submitted, Action::Invalidate, false, false, true, true) => Some(Phase::Stale),
        (Phase::Submitted, Action::Invalidate, true, false, false, false) => Some(Phase::Stale),
        (Phase::Submitted, Action::Invalidate, true, false, false, true) => Some(Phase::Stale),
        (Phase::Submitted, Action::Invalidate, true, false, true, false) => Some(Phase::Stale),
        (Phase::Submitted, Action::Invalidate, true, false, true, true) => Some(Phase::Stale),
        _ => None,
    }
}
