// Generated from slots/spec/Slots.lean.
pub const RULES: &str = "A machine keeps a fixed number of work slots. Each slot is one Git worktree and one scratch folder, reused by one claim after another. A claim takes the first free slot that it can prepare and lasts until it is released; a free slot it cannot prepare stays free for the next claim to try again, and a held slot is never taken. When every slot is held the request is refused and names the holders. A claim returns a token; releasing requires the token of the slot's current claim, so an earlier holder changes nothing after its slot has been claimed again. A release refuses to drop uncommitted changes or commits that no reference reaches unless it is told to discard them.\n\nRelease trims ignored files only when the visible size in whole MiB exceeds the slot limit. An incomplete first scan warns and gives a lower bound. If that bound exceeds the limit, release asks Git to clear all ignored files directly. If a complete scan shows an excess, Git first tries to remove ignored files under target/ at the worktree root. Release skips the full clean only if that succeeds and a complete second scan fits the limit.\n";

/// A machine keeps a fixed number of work slots.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn default_slots() -> u64 {
    3
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn maximum_slots() -> u64 {
    16
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn valid_count(count: u64) -> bool {
    (1 <= count) && (count <= maximum_slots())
}

/// Above this size in whole MiB, release starts trimming ignored output.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn default_megabytes() -> u64 {
    8192
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn overgrown(megabytes: u64, limit: u64) -> bool {
    limit < megabytes
}

/// Only a successful first clean and a complete measurement supply a remaining size.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn clear_remainder(remaining: Option<u64>, limit: u64) -> bool {
    match remaining {
        None => true,
        Some(n) => overgrown(n, limit),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Claim,
    Release,
}

/// Whether a slot is held after `action`, or `none` when the action is refused.
/// `token` says that the request carries the token of the slot's current claim.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn step(held: bool, token: bool, action: Action) -> Option<bool> {
    match action {
        Action::Claim => {
            if held {
                None
            } else {
                Some(true)
            }
        }
        Action::Release => {
            if held && token {
                Some(false)
            } else {
                None
            }
        }
    }
}

/// Releasing drops what the slot holds, so work that exists nowhere else needs an explicit discard:
/// uncommitted changes, or commits that no branch or other reference reaches.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn releasable(uncommitted: bool, unreferenced: bool, discard: bool) -> bool {
    discard || (!uncommitted && !unreferenced)
}

/// The position of the slot to claim: the first that is not held.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn choose(held: &[bool]) -> Option<u64> {
    held.iter().position(|&x| !x).map(|index| index as u64)
}

/// The board and a claim use the same mask before any preparation attempt.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn vacancies(held: &[bool]) -> u64 {
    held.iter().filter(|&&x| !x).cloned().collect::<Vec<_>>().len() as u64
}

/// Annotate a candidate when this CLI has no opening or cannot read the inventory.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn vacancy_note(free: Option<u64>) -> String {
    if free.is_none() {
        " (local capacity unknown)".to_owned()
    } else if free == Some(0) {
        " withheld: no empty slot for this CLI".to_owned()
    } else {
        "".to_owned()
    }
}

/// Trust is granted only by recorded consent for this machine and agent. A pre-existing entry is never owned by ac, and revocation removes only an entry ac previously added.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn trust_add(consented: bool, present: bool) -> bool {
    consented && !present
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn trust_remove(consented: bool, owned: bool, unchanged: bool) -> bool {
    (!consented && owned) && unchanged
}

#[cfg(test)]
#[rustfmt::skip]
impl crate::test_lean::Case for Action {
    fn read(value: &serde_json::Value) -> Self {
        match value[0].as_str().unwrap() {
            "Claim" => Self::Claim,
            "Release" => Self::Release,
            other => panic!("{other}"),
        }
    }
    fn show(&self) -> serde_json::Value {
        match self {
            Self::Claim => serde_json::json!(["Claim"]),
            Self::Release => serde_json::json!(["Release"]),
        }
    }
}

#[cfg(test)]
#[rustfmt::skip]
pub fn rule(name: &str, args: &[serde_json::Value]) -> Option<serde_json::Value> {
    use crate::test_lean::Case;
    Some(match name {
        "default_slots" => default_slots().show(),
        "maximum_slots" => maximum_slots().show(),
        "valid_count" => valid_count(Case::read(&args[0])).show(),
        "default_megabytes" => default_megabytes().show(),
        "overgrown" => overgrown(Case::read(&args[0]), Case::read(&args[1])).show(),
        "clear_remainder" => clear_remainder(Case::read(&args[0]), Case::read(&args[1])).show(),
        "step" => step(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2])).show(),
        "releasable" => releasable(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2])).show(),
        "choose" => choose(&<Vec<bool>>::read(&args[0])).show(),
        "vacancies" => vacancies(&<Vec<bool>>::read(&args[0])).show(),
        "vacancy_note" => vacancy_note(Case::read(&args[0])).show(),
        "trust_add" => trust_add(Case::read(&args[0]), Case::read(&args[1])).show(),
        "trust_remove" => trust_remove(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2])).show(),
        _ => return None,
    })
}
