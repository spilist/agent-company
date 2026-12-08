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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StoreAction {
    Known,
    Refer,
    Extend,
    ByLength,
    Open,
    Apart,
    Damaged,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Past {
    Missing,
    Nothing,
    Agreeing,
    Differing,
}

pub fn store_action(
    recorded: bool,
    present: bool,
    stored: u64,
    incoming: u64,
    agrees: bool,
    past: Past,
) -> StoreAction {
    use std::cmp::Ordering::{Equal, Greater, Less};
    match (recorded, present, agrees, stored.cmp(&incoming), past) {
        (false, false, false, Less, Past::Missing) => StoreAction::Open,
        (false, false, false, Less, Past::Nothing) => StoreAction::Open,
        (false, false, false, Less, Past::Agreeing) => StoreAction::Open,
        (false, false, false, Less, Past::Differing) => StoreAction::Open,
        (false, false, false, Equal, Past::Missing) => StoreAction::Open,
        (false, false, false, Equal, Past::Nothing) => StoreAction::Open,
        (false, false, false, Equal, Past::Agreeing) => StoreAction::Open,
        (false, false, false, Equal, Past::Differing) => StoreAction::Open,
        (false, false, false, Greater, Past::Missing) => StoreAction::Open,
        (false, false, false, Greater, Past::Nothing) => StoreAction::Open,
        (false, false, false, Greater, Past::Agreeing) => StoreAction::Open,
        (false, false, false, Greater, Past::Differing) => StoreAction::Open,
        (false, false, true, Less, Past::Missing) => StoreAction::Open,
        (false, false, true, Less, Past::Nothing) => StoreAction::Open,
        (false, false, true, Less, Past::Agreeing) => StoreAction::Open,
        (false, false, true, Less, Past::Differing) => StoreAction::Open,
        (false, false, true, Equal, Past::Missing) => StoreAction::Open,
        (false, false, true, Equal, Past::Nothing) => StoreAction::Open,
        (false, false, true, Equal, Past::Agreeing) => StoreAction::Open,
        (false, false, true, Equal, Past::Differing) => StoreAction::Open,
        (false, false, true, Greater, Past::Missing) => StoreAction::Open,
        (false, false, true, Greater, Past::Nothing) => StoreAction::Open,
        (false, false, true, Greater, Past::Agreeing) => StoreAction::Open,
        (false, false, true, Greater, Past::Differing) => StoreAction::Open,
        (false, true, false, Less, Past::Missing) => StoreAction::Damaged,
        (false, true, false, Less, Past::Nothing) => StoreAction::Apart,
        (false, true, false, Less, Past::Agreeing) => StoreAction::Apart,
        (false, true, false, Less, Past::Differing) => StoreAction::Apart,
        (false, true, false, Equal, Past::Missing) => StoreAction::Damaged,
        (false, true, false, Equal, Past::Nothing) => StoreAction::Apart,
        (false, true, false, Equal, Past::Agreeing) => StoreAction::Apart,
        (false, true, false, Equal, Past::Differing) => StoreAction::Apart,
        (false, true, false, Greater, Past::Missing) => StoreAction::Damaged,
        (false, true, false, Greater, Past::Nothing) => StoreAction::Apart,
        (false, true, false, Greater, Past::Agreeing) => StoreAction::Apart,
        (false, true, false, Greater, Past::Differing) => StoreAction::Apart,
        (false, true, true, Less, Past::Missing) => StoreAction::Damaged,
        (false, true, true, Less, Past::Nothing) => StoreAction::Extend,
        (false, true, true, Less, Past::Agreeing) => StoreAction::Extend,
        (false, true, true, Less, Past::Differing) => StoreAction::Apart,
        (false, true, true, Equal, Past::Missing) => StoreAction::Damaged,
        (false, true, true, Equal, Past::Nothing) => StoreAction::Refer,
        (false, true, true, Equal, Past::Agreeing) => StoreAction::Refer,
        (false, true, true, Equal, Past::Differing) => StoreAction::Refer,
        (false, true, true, Greater, Past::Missing) => StoreAction::Damaged,
        (false, true, true, Greater, Past::Nothing) => StoreAction::ByLength,
        (false, true, true, Greater, Past::Agreeing) => StoreAction::ByLength,
        (false, true, true, Greater, Past::Differing) => StoreAction::ByLength,
        (true, false, false, Less, Past::Missing) => StoreAction::Known,
        (true, false, false, Less, Past::Nothing) => StoreAction::Known,
        (true, false, false, Less, Past::Agreeing) => StoreAction::Known,
        (true, false, false, Less, Past::Differing) => StoreAction::Known,
        (true, false, false, Equal, Past::Missing) => StoreAction::Known,
        (true, false, false, Equal, Past::Nothing) => StoreAction::Known,
        (true, false, false, Equal, Past::Agreeing) => StoreAction::Known,
        (true, false, false, Equal, Past::Differing) => StoreAction::Known,
        (true, false, false, Greater, Past::Missing) => StoreAction::Known,
        (true, false, false, Greater, Past::Nothing) => StoreAction::Known,
        (true, false, false, Greater, Past::Agreeing) => StoreAction::Known,
        (true, false, false, Greater, Past::Differing) => StoreAction::Known,
        (true, false, true, Less, Past::Missing) => StoreAction::Known,
        (true, false, true, Less, Past::Nothing) => StoreAction::Known,
        (true, false, true, Less, Past::Agreeing) => StoreAction::Known,
        (true, false, true, Less, Past::Differing) => StoreAction::Known,
        (true, false, true, Equal, Past::Missing) => StoreAction::Known,
        (true, false, true, Equal, Past::Nothing) => StoreAction::Known,
        (true, false, true, Equal, Past::Agreeing) => StoreAction::Known,
        (true, false, true, Equal, Past::Differing) => StoreAction::Known,
        (true, false, true, Greater, Past::Missing) => StoreAction::Known,
        (true, false, true, Greater, Past::Nothing) => StoreAction::Known,
        (true, false, true, Greater, Past::Agreeing) => StoreAction::Known,
        (true, false, true, Greater, Past::Differing) => StoreAction::Known,
        (true, true, false, Less, Past::Missing) => StoreAction::Known,
        (true, true, false, Less, Past::Nothing) => StoreAction::Known,
        (true, true, false, Less, Past::Agreeing) => StoreAction::Known,
        (true, true, false, Less, Past::Differing) => StoreAction::Known,
        (true, true, false, Equal, Past::Missing) => StoreAction::Known,
        (true, true, false, Equal, Past::Nothing) => StoreAction::Known,
        (true, true, false, Equal, Past::Agreeing) => StoreAction::Known,
        (true, true, false, Equal, Past::Differing) => StoreAction::Known,
        (true, true, false, Greater, Past::Missing) => StoreAction::Known,
        (true, true, false, Greater, Past::Nothing) => StoreAction::Known,
        (true, true, false, Greater, Past::Agreeing) => StoreAction::Known,
        (true, true, false, Greater, Past::Differing) => StoreAction::Known,
        (true, true, true, Less, Past::Missing) => StoreAction::Known,
        (true, true, true, Less, Past::Nothing) => StoreAction::Known,
        (true, true, true, Less, Past::Agreeing) => StoreAction::Known,
        (true, true, true, Less, Past::Differing) => StoreAction::Known,
        (true, true, true, Equal, Past::Missing) => StoreAction::Known,
        (true, true, true, Equal, Past::Nothing) => StoreAction::Known,
        (true, true, true, Equal, Past::Agreeing) => StoreAction::Known,
        (true, true, true, Equal, Past::Differing) => StoreAction::Known,
        (true, true, true, Greater, Past::Missing) => StoreAction::Known,
        (true, true, true, Greater, Past::Nothing) => StoreAction::Known,
        (true, true, true, Greater, Past::Agreeing) => StoreAction::Known,
        (true, true, true, Greater, Past::Differing) => StoreAction::Known,
    }
}

pub fn past_of(available: u64, stored: u64, tail_agrees: bool) -> Past {
    use std::cmp::Ordering::{Equal, Greater, Less};
    match (available.cmp(&stored), tail_agrees) {
        (Less, false) => Past::Missing,
        (Less, true) => Past::Missing,
        (Equal, false) => Past::Nothing,
        (Equal, true) => Past::Nothing,
        (Greater, false) => Past::Differing,
        (Greater, true) => Past::Agreeing,
    }
}

pub fn holds(stored: u64, incoming: u64, agrees: bool) -> bool {
    use std::cmp::Ordering::{Equal, Greater, Less};
    match (stored.cmp(&incoming), agrees) {
        (Less, false) => false,
        (Less, true) => false,
        (Equal, false) => false,
        (Equal, true) => true,
        (Greater, false) => false,
        (Greater, true) => true,
    }
}

pub fn rebuild_from(originals: &[(u64, bool)]) -> Option<u64> {
    originals
        .iter()
        .filter(|original| original.1)
        .map(|original| original.0)
        .max()
}
