// Generated from slots/spec/Slots.lean.
pub const RULES: &str = "A machine keeps a fixed number of work slots. Each slot is one Git worktree and one scratch folder, reused by one claim after another. A claim takes a free slot, or a slot whose claim has passed its deadline, preferring a free slot and then a slot whose worktree already belongs to the requested repository. A claim that has not passed its deadline is never taken. A claim returns a token; renewing and releasing require the token of the slot's current claim, so an earlier holder changes nothing after its slot has been claimed again. The holder may renew or release a lapsed claim until someone else claims the slot; renewing never shortens a claim. When every slot is held by a running claim the request is refused and names the holders. A release refuses to drop uncommitted changes or commits that no reference reaches unless it is told to discard them. A released slot that has grown past its size limit drops the files Git ignores. Claiming a lapsed slot first saves its uncommitted changes as one patch and points one reference at its commits. The claim is recorded before the slot is emptied, so an earlier holder's token stops working before its content changes.\n";
pub const DEFAULT_SLOTS: u64 = 3;
pub const MAXIMUM_SLOTS: u64 = 16;
pub const DEFAULT_HOURS: u64 = 2;
pub const MAXIMUM_HOURS: u64 = 24;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Claim,
    Renew,
    Release,
}

pub fn valid_count(count: u64) -> bool {
    (1..=MAXIMUM_SLOTS).contains(&count)
}

pub const DEFAULT_MEGABYTES: u64 = 3072;

/// Whether a released slot has outgrown what it may keep.
pub fn overgrown(megabytes: u64, limit: u64) -> bool {
    limit < megabytes
}

pub fn valid_hours(hours: u64) -> bool {
    (1..=MAXIMUM_HOURS).contains(&hours)
}

/// A claim has lapsed once the clock has passed its deadline.
pub fn lapsed(deadline: u64, now: u64) -> bool {
    deadline < now
}

/// The deadline after renewing: the span from now, and never earlier than before.
pub fn renewed(deadline: u64, now: u64, span: u64) -> u64 {
    deadline.max(now + span)
}

/// Whether a release may drop what the slot holds.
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

/// Whether a slot is held after the action; `None` refuses it.
#[rustfmt::skip]
pub fn step(held: bool, lapsed: bool, token: bool, action: Action) -> Option<bool> {
    match (held, lapsed, token, action) {
        (false, false, false, Action::Claim) => Some(true),
        (false, false, true, Action::Claim) => Some(true),
        (false, true, false, Action::Claim) => Some(true),
        (false, true, true, Action::Claim) => Some(true),
        (true, false, true, Action::Renew) => Some(true),
        (true, false, true, Action::Release) => Some(false),
        (true, true, false, Action::Claim) => Some(true),
        (true, true, true, Action::Claim) => Some(true),
        (true, true, true, Action::Renew) => Some(true),
        (true, true, true, Action::Release) => Some(false),
        _ => None,
    }
}

/// Preference among slots, lowest first; `None` cannot be claimed.
#[rustfmt::skip]
pub fn rank(held: bool, lapsed: bool, same: bool) -> Option<u8> {
    match (held, lapsed, same) {
        (false, false, false) => Some(1),
        (false, false, true) => Some(0),
        (false, true, false) => Some(1),
        (false, true, true) => Some(0),
        (true, true, false) => Some(3),
        (true, true, true) => Some(2),
        _ => None,
    }
}

/// The position of the slot to claim: the best rank, and the earliest slot among equals.
pub fn choose(slots: &[(bool, bool, bool)]) -> Option<usize> {
    slots
        .iter()
        .enumerate()
        .filter_map(|(index, &(held, lapsed, same))| Some((rank(held, lapsed, same)?, index)))
        .min()
        .map(|(_, index)| index)
}
