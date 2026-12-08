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
}

pub fn store_action(
    recorded: bool,
    present: bool,
    stored: u64,
    incoming: u64,
    agrees: bool,
) -> StoreAction {
    match (recorded, present, agrees, stored.cmp(&incoming)) {
        (false, false, false, std::cmp::Ordering::Less) => StoreAction::Open,
        (false, false, false, std::cmp::Ordering::Equal) => StoreAction::Open,
        (false, false, false, std::cmp::Ordering::Greater) => StoreAction::Open,
        (false, false, true, std::cmp::Ordering::Less) => StoreAction::Open,
        (false, false, true, std::cmp::Ordering::Equal) => StoreAction::Open,
        (false, false, true, std::cmp::Ordering::Greater) => StoreAction::Open,
        (false, true, false, std::cmp::Ordering::Less) => StoreAction::Apart,
        (false, true, false, std::cmp::Ordering::Equal) => StoreAction::Apart,
        (false, true, false, std::cmp::Ordering::Greater) => StoreAction::Apart,
        (false, true, true, std::cmp::Ordering::Less) => StoreAction::Extend,
        (false, true, true, std::cmp::Ordering::Equal) => StoreAction::Refer,
        (false, true, true, std::cmp::Ordering::Greater) => StoreAction::ByLength,
        (true, false, false, std::cmp::Ordering::Less) => StoreAction::Known,
        (true, false, false, std::cmp::Ordering::Equal) => StoreAction::Known,
        (true, false, false, std::cmp::Ordering::Greater) => StoreAction::Known,
        (true, false, true, std::cmp::Ordering::Less) => StoreAction::Known,
        (true, false, true, std::cmp::Ordering::Equal) => StoreAction::Known,
        (true, false, true, std::cmp::Ordering::Greater) => StoreAction::Known,
        (true, true, false, std::cmp::Ordering::Less) => StoreAction::Known,
        (true, true, false, std::cmp::Ordering::Equal) => StoreAction::Known,
        (true, true, false, std::cmp::Ordering::Greater) => StoreAction::Known,
        (true, true, true, std::cmp::Ordering::Less) => StoreAction::Known,
        (true, true, true, std::cmp::Ordering::Equal) => StoreAction::Known,
        (true, true, true, std::cmp::Ordering::Greater) => StoreAction::Known,
    }
}

pub fn holds(stored: u64, incoming: u64, agrees: bool) -> bool {
    agrees && incoming <= stored
}
