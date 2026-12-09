// Generated from slots/spec/Slots.lean.
pub const RULES: &str = "A machine keeps a fixed number of work slots. Each slot is one Git worktree and one scratch folder, reused by one claim after another. A claim takes the first free slot and lasts until it is released; a held slot is never taken. When every slot is held the request is refused and names the holders. A claim returns a token; releasing requires the token of the slot's current claim, so an earlier holder changes nothing after its slot has been claimed again. A release refuses to drop uncommitted changes or commits that no reference reaches unless it is told to discard them. A released slot that has grown past its size limit drops the files Git ignores.\n";
pub const DEFAULT_SLOTS: u64 = 3;
pub const MAXIMUM_SLOTS: u64 = 16;
pub const DEFAULT_MEGABYTES: u64 = 3072;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Claim,
    Release,
}

pub fn valid_count(count: u64) -> bool {
    (1..=MAXIMUM_SLOTS).contains(&count)
}

pub fn overgrown(megabytes: u64, limit: u64) -> bool {
    limit < megabytes
}

#[rustfmt::skip]
pub fn releasable(uncommitted: bool, unreferenced: bool, discard: bool) -> bool {
    match (uncommitted, unreferenced, discard) {
        (false, false, false) => true,
        (false, false, true) => true,
        (false, true, false) => false,
        (false, true, true) => true,
        (true, false, false) => false,
        (true, false, true) => true,
        (true, true, false) => false,
        (true, true, true) => true,
    }
}

#[rustfmt::skip]
pub fn step(held: bool, token: bool, action: Action) -> Option<bool> {
    match (held, token, action) {
        (false, false, Action::Claim) => Some(true),
        (false, true, Action::Claim) => Some(true),
        (true, true, Action::Release) => Some(false),
        _ => None,
    }
}

pub fn choose(held: &[bool]) -> Option<usize> {
    held.iter().position(|held| !held)
}
