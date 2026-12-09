// Generated from journal/spec/Delivery.lean.
pub const RULES: &str = "A new native attempt requires the intended authenticated identity, current routing, an observed idle provider and a due conversation. A conversation with a hold is due once its oldest unread input has waited that long or a non-automated author has written unread input; without a hold it is always due. Busy, question and unavailable observations leave input pending without claiming it. Before external I/O its state is uncertain. A claim replay never grants another submission. Submitted and uncertain attempts do not begin again. Only the intended session records receipt after reading; stale routing acknowledges no messages. A deliberate retry of an uncertain attempt requires current routing, manage authority, and separate recorded assertions of non-submission and permanent quiescence of the old sender and in-flight effect. These assertions are not proved by their input format. Provider acceptance, receiver receipt, work completion and knowledge incorporation are distinct.\n";

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Availability {
    Idle,
    Busy,
    Question,
    Unavailable,
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing)]
pub fn can_start(availability: Availability) -> bool {
    availability == Availability::Idle
}

/// A conversation is due when a non-automated author wrote unread input (`direct`) or its
/// oldest unread input has waited at least the conversation's hold.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing)]
pub fn due(hold: u64, age: u64, direct: bool) -> bool {
    direct || (hold <= age)
}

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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub enum Guard {
    Identity,
    Routed,
    Resolver,
    NotSubmitted,
    Quiescent,
}

/// The facts a decision reads, one for each guard.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Facts {
    pub identity: bool,
    pub routed: bool,
    pub resolver: bool,
    pub not_submitted: bool,
    pub quiescent: bool,
}

#[rustfmt::skip]
impl Facts {
    #[allow(dead_code)]
    pub fn get(&self, guard: Guard) -> bool {
        match guard {
            Guard::Identity => self.identity,
            Guard::Routed => self.routed,
            Guard::Resolver => self.resolver,
            Guard::NotSubmitted => self.not_submitted,
            Guard::Quiescent => self.quiescent,
        }
    }
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing)]
pub fn blocks(phase: Phase, current: bool, received: bool, conflict: bool) -> bool {
    current && (conflict || (!received && ((phase == Phase::Uncertain) || (phase == Phase::Submitted))))
}

/// How an attempt reads to a person: one left unresolved on a route that has since been replaced
/// reads as stale, whatever phase it stopped in.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing)]
pub fn shown(phase: Phase, current: bool) -> Phase {
    if !current && ((phase == Phase::Uncertain) || (phase == Phase::Submitted)) {
        Phase::Stale
    } else {
        phase
    }
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing)]
pub fn phase_label(x: Phase) -> String {
    match x {
        Phase::Pending => "Delivery pending".to_owned(),
        Phase::Uncertain => "Delivery uncertain".to_owned(),
        Phase::Submitted => "Notification accepted".to_owned(),
        Phase::Received => "Received by session".to_owned(),
        Phase::Stale => "Stale route".to_owned(),
        Phase::Retryable => "Retry authorized".to_owned(),
    }
}

/// The words an attempt is shown with: one left unresolved on a replaced route reads as stale.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing)]
pub fn label(phase: Phase, current: bool) -> String {
    phase_label(shown(phase, current))
}

/// What an attempt's reader is told beside its phase.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Note {
    Paused,
    Unread,
    Read,
    Acknowledged,
    None,
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing)]
pub fn note(phase: Phase, current: bool, received: bool) -> Note {
    if (current && (phase == Phase::Uncertain)) && !received {
        Note::Paused
    } else if (current && (phase == Phase::Submitted)) && !received {
        Note::Unread
    } else if phase == Phase::Received {
        Note::Read
    } else if received {
        Note::Acknowledged
    } else {
        Note::None
    }
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing)]
pub fn step(phase: Phase, action: Action, facts: &Facts) -> Option<Phase> {
    match (phase, action) {
        (Phase::Pending, Action::Begin) => {
            if facts.identity && facts.routed {
                Some(Phase::Uncertain)
            } else {
                None
            }
        }
        (Phase::Uncertain, Action::Submit) => {
            if facts.identity {
                Some(Phase::Submitted)
            } else {
                None
            }
        }
        (Phase::Received, Action::Submit) => {
            if facts.identity {
                Some(Phase::Received)
            } else {
                None
            }
        }
        (Phase::Stale, Action::Submit) => {
            if facts.identity {
                Some(Phase::Stale)
            } else {
                None
            }
        }
        (Phase::Retryable, Action::Submit) => {
            if facts.identity {
                Some(Phase::Retryable)
            } else {
                None
            }
        }
        (Phase::Uncertain, Action::Receive) => {
            if facts.identity {
                Some(if facts.routed {
                    Phase::Received
                } else {
                    Phase::Stale
                })
            } else {
                None
            }
        }
        (Phase::Submitted, Action::Receive) => {
            if facts.identity {
                Some(if facts.routed {
                    Phase::Received
                } else {
                    Phase::Stale
                })
            } else {
                None
            }
        }
        (Phase::Pending, Action::Invalidate) => {
            if !facts.routed {
                Some(Phase::Stale)
            } else {
                None
            }
        }
        (Phase::Uncertain, Action::Invalidate) => {
            if !facts.routed {
                Some(Phase::Stale)
            } else {
                None
            }
        }
        (Phase::Submitted, Action::Invalidate) => {
            if !facts.routed {
                Some(Phase::Stale)
            } else {
                None
            }
        }
        (Phase::Uncertain, Action::Retry) => {
            if ((facts.resolver && facts.not_submitted) && facts.quiescent) && facts.routed {
                Some(Phase::Retryable)
            } else {
                None
            }
        }
        (_, _) => None,
    }
}

#[cfg(test)]
#[rustfmt::skip]
impl crate::test_lean::Case for Availability {
    fn read(value: &serde_json::Value) -> Self {
        match value[0].as_str().unwrap() {
            "Idle" => Self::Idle,
            "Busy" => Self::Busy,
            "Question" => Self::Question,
            "Unavailable" => Self::Unavailable,
            other => panic!("{other}"),
        }
    }
    fn show(&self) -> serde_json::Value {
        match self {
            Self::Idle => serde_json::json!(["Idle"]),
            Self::Busy => serde_json::json!(["Busy"]),
            Self::Question => serde_json::json!(["Question"]),
            Self::Unavailable => serde_json::json!(["Unavailable"]),
        }
    }
}

#[cfg(test)]
#[rustfmt::skip]
impl crate::test_lean::Case for Phase {
    fn read(value: &serde_json::Value) -> Self {
        match value[0].as_str().unwrap() {
            "Pending" => Self::Pending,
            "Uncertain" => Self::Uncertain,
            "Submitted" => Self::Submitted,
            "Received" => Self::Received,
            "Stale" => Self::Stale,
            "Retryable" => Self::Retryable,
            other => panic!("{other}"),
        }
    }
    fn show(&self) -> serde_json::Value {
        match self {
            Self::Pending => serde_json::json!(["Pending"]),
            Self::Uncertain => serde_json::json!(["Uncertain"]),
            Self::Submitted => serde_json::json!(["Submitted"]),
            Self::Received => serde_json::json!(["Received"]),
            Self::Stale => serde_json::json!(["Stale"]),
            Self::Retryable => serde_json::json!(["Retryable"]),
        }
    }
}

#[cfg(test)]
#[rustfmt::skip]
impl crate::test_lean::Case for Action {
    fn read(value: &serde_json::Value) -> Self {
        match value[0].as_str().unwrap() {
            "Begin" => Self::Begin,
            "Submit" => Self::Submit,
            "Receive" => Self::Receive,
            "Invalidate" => Self::Invalidate,
            "Retry" => Self::Retry,
            other => panic!("{other}"),
        }
    }
    fn show(&self) -> serde_json::Value {
        match self {
            Self::Begin => serde_json::json!(["Begin"]),
            Self::Submit => serde_json::json!(["Submit"]),
            Self::Receive => serde_json::json!(["Receive"]),
            Self::Invalidate => serde_json::json!(["Invalidate"]),
            Self::Retry => serde_json::json!(["Retry"]),
        }
    }
}

#[cfg(test)]
#[rustfmt::skip]
impl crate::test_lean::Case for Guard {
    fn read(value: &serde_json::Value) -> Self {
        match value[0].as_str().unwrap() {
            "Identity" => Self::Identity,
            "Routed" => Self::Routed,
            "Resolver" => Self::Resolver,
            "NotSubmitted" => Self::NotSubmitted,
            "Quiescent" => Self::Quiescent,
            other => panic!("{other}"),
        }
    }
    fn show(&self) -> serde_json::Value {
        match self {
            Self::Identity => serde_json::json!(["Identity"]),
            Self::Routed => serde_json::json!(["Routed"]),
            Self::Resolver => serde_json::json!(["Resolver"]),
            Self::NotSubmitted => serde_json::json!(["NotSubmitted"]),
            Self::Quiescent => serde_json::json!(["Quiescent"]),
        }
    }
}

#[cfg(test)]
#[rustfmt::skip]
impl crate::test_lean::Case for Facts {
    fn read(value: &serde_json::Value) -> Self {
        Self { identity: crate::test_lean::Case::read(&value[0]), routed: crate::test_lean::Case::read(&value[1]), resolver: crate::test_lean::Case::read(&value[2]), not_submitted: crate::test_lean::Case::read(&value[3]), quiescent: crate::test_lean::Case::read(&value[4]) }
    }
    fn show(&self) -> serde_json::Value {
        serde_json::json!([self.identity, self.routed, self.resolver, self.not_submitted, self.quiescent])
    }
}

#[cfg(test)]
#[rustfmt::skip]
impl crate::test_lean::Case for Note {
    fn read(value: &serde_json::Value) -> Self {
        match value[0].as_str().unwrap() {
            "Paused" => Self::Paused,
            "Unread" => Self::Unread,
            "Read" => Self::Read,
            "Acknowledged" => Self::Acknowledged,
            "None" => Self::None,
            other => panic!("{other}"),
        }
    }
    fn show(&self) -> serde_json::Value {
        match self {
            Self::Paused => serde_json::json!(["Paused"]),
            Self::Unread => serde_json::json!(["Unread"]),
            Self::Read => serde_json::json!(["Read"]),
            Self::Acknowledged => serde_json::json!(["Acknowledged"]),
            Self::None => serde_json::json!(["None"]),
        }
    }
}

#[cfg(test)]
#[rustfmt::skip]
pub fn rule(name: &str, args: &[serde_json::Value]) -> Option<serde_json::Value> {
    use crate::test_lean::Case;
    Some(match name {
        "can_start" => can_start(Case::read(&args[0])).show(),
        "due" => due(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2])).show(),
        "blocks" => blocks(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2]), Case::read(&args[3])).show(),
        "shown" => shown(Case::read(&args[0]), Case::read(&args[1])).show(),
        "phase_label" => phase_label(Case::read(&args[0])).show(),
        "label" => label(Case::read(&args[0]), Case::read(&args[1])).show(),
        "note" => note(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2])).show(),
        "step" => step(Case::read(&args[0]), Case::read(&args[1]), &<Facts>::read(&args[2])).show(),
        _ => return None,
    })
}
