// Generated from conversations/spec/Contract.lean.
#[derive(Debug, PartialEq, Eq)]
pub enum Disposition {
    Insert,
    Replay,
    Conflict,
}

pub fn classify(present: bool, identical: bool) -> Disposition {
    match (present, identical) {
        (false, false) => Disposition::Insert,
        (false, true) => Disposition::Insert,
        (true, false) => Disposition::Conflict,
        (true, true) => Disposition::Replay,
    }
}

pub fn source_continues(previous: &[u8], incoming: &[u8]) -> bool {
    previous.len() <= incoming.len() && incoming.get(..previous.len()) == Some(previous)
}

#[derive(Debug, PartialEq, Eq)]
pub enum HeadAction {
    Select,
    Replay,
    Conflict,
}

pub fn classify_head(already_selected: bool, matches_expected: bool) -> HeadAction {
    match (already_selected, matches_expected) {
        (false, false) => HeadAction::Conflict,
        (false, true) => HeadAction::Select,
        (true, false) => HeadAction::Replay,
        (true, true) => HeadAction::Replay,
    }
}

pub fn valid_range(start: u64, stop: u64, available: u64) -> bool {
    start < stop && stop <= available
}

pub fn before_cut(ordinal: u64, stop: u64) -> bool {
    ordinal < stop
}
