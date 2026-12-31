// Generated from threads/spec/Promise.lean.
/// A promise refers to an actual human message in the same conversation. Its author is an agent.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn promise_allowed(source_is_commander: bool, same_thread: bool, is_session: bool) -> bool {
    (source_is_commander && same_thread) && is_session
}

/// An outcome uses an existing response, task or reasoned refusal.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn outcome_kind(kind: &str) -> bool {
    (((*kind == *(&"answered".to_owned())) || (*kind == *(&"work".to_owned()))) || (*kind == *(&"declined".to_owned()))) || (*kind == *(&"handed_over".to_owned()))
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn outcome_reason(declined: bool, has_reason: bool) -> bool {
    !declined || has_reason
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn reply_kind(kind: &str) -> bool {
    ((*kind == *(&"answered".to_owned())) || (*kind == *(&"declined".to_owned()))) || (*kind == *(&"handed_over".to_owned()))
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn evidence_reference(found: bool, hash: bool) -> bool {
    found || hash
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PromiseStatus {
    Open_,
    Fulfilled,
    Withdrawn,
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn promise_status(resolved: bool, evidence: bool) -> PromiseStatus {
    if !resolved {
        PromiseStatus::Open_
    } else if evidence {
        PromiseStatus::Fulfilled
    } else {
        PromiseStatus::Withdrawn
    }
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn promise_overdue(is_open: bool, deadline: u64, now: u64) -> bool {
    is_open && (deadline < now)
}

/// One open promise can end once, either with evidence or with a reason, never both.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn promise_resolution(is_open: bool, owner: bool, evidence: bool, reason: bool) -> bool {
    (is_open && owner) && ((evidence && !reason) || (!evidence && reason))
}

/// An observable outcome names one existing record: a task, a comment, or a commit.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn promise_outcome_kind(kind: &str) -> bool {
    ((*kind == *(&"task".to_owned())) || (*kind == *(&"comment".to_owned()))) || (*kind == *(&"commit".to_owned()))
}

/// A bound outcome can be judged when its kind is known, its record exists, and
/// its phase (for a task) names a phase. An unbound promise is always checkable:
/// a human judges its evidence at resolution. The phase name itself is read from
/// the store in Rust; the rule takes its validity as a fact. For a commit, the
/// record counts as existing only when the promise's repository checkout knows the
/// commit and its git answers whether the commit is on the named main branch;
/// without that checkout or answer, the condition is wrong and stays unjudged.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn promise_outcome_checkable(bound: bool, kind_valid: bool, ref_found: bool, phase_valid: bool) -> bool {
    !bound || ((kind_valid && ref_found) && phase_valid)
}

/// A checkable outcome holds when its record matches what the promise bound:
/// the task has reached the phase, the comment exists, or the commit has entered
/// the named main branch of the promise's repository checkout.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn promise_outcome_holds(checkable: bool, matched: bool) -> bool {
    checkable && matched
}

/// An overdue promise alerts exactly once: while it is open and overdue,
/// before its notification is recorded.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn promise_overdue_alert(is_open: bool, overdue: bool, already_notified: bool) -> bool {
    (is_open && overdue) && !already_notified
}

/// An open promise can be rebound once by its owner, while it is still open.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn promise_rebind(is_open: bool, owner: bool) -> bool {
    is_open && owner
}

/// A bound promise is resolved only with evidence naming its bound outcome.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn evidence_matches_bound(bound: bool, outcome_ref: &str, evidence: &str) -> bool {
    !bound || (*outcome_ref == *evidence)
}

/// When the bound outcome is observed exactly matching, ac closes that promise
/// itself and records the matching record as its evidence. A promise that is
/// unbound, unchecked or unmatched stays open. The facts are read from the store
/// in Rust; the rule decides only whether the close is due.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn promise_auto_close(is_open: bool, bound: bool, checkable: bool, holds: bool) -> bool {
    ((is_open && bound) && checkable) && holds
}

#[cfg(test)]
#[rustfmt::skip]
impl crate::test_lean::Case for PromiseStatus {
    fn read(value: &serde_json::Value) -> Self {
        match value[0].as_str().unwrap() {
            "Open_" => Self::Open_,
            "Fulfilled" => Self::Fulfilled,
            "Withdrawn" => Self::Withdrawn,
            other => panic!("{other}"),
        }
    }
    fn show(&self) -> serde_json::Value {
        match self {
            Self::Open_ => serde_json::json!(["Open_"]),
            Self::Fulfilled => serde_json::json!(["Fulfilled"]),
            Self::Withdrawn => serde_json::json!(["Withdrawn"]),
        }
    }
}

#[cfg(test)]
#[rustfmt::skip]
pub fn rule(name: &str, args: &[serde_json::Value]) -> Option<serde_json::Value> {
    use crate::test_lean::Case;
    Some(match name {
        "promise_allowed" => promise_allowed(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2])).show(),
        "outcome_kind" => outcome_kind(&<String>::read(&args[0])).show(),
        "outcome_reason" => outcome_reason(Case::read(&args[0]), Case::read(&args[1])).show(),
        "reply_kind" => reply_kind(&<String>::read(&args[0])).show(),
        "evidence_reference" => evidence_reference(Case::read(&args[0]), Case::read(&args[1])).show(),
        "promise_status" => promise_status(Case::read(&args[0]), Case::read(&args[1])).show(),
        "promise_overdue" => promise_overdue(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2])).show(),
        "promise_resolution" => promise_resolution(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2]), Case::read(&args[3])).show(),
        "promise_outcome_kind" => promise_outcome_kind(&<String>::read(&args[0])).show(),
        "promise_outcome_checkable" => promise_outcome_checkable(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2]), Case::read(&args[3])).show(),
        "promise_outcome_holds" => promise_outcome_holds(Case::read(&args[0]), Case::read(&args[1])).show(),
        "promise_overdue_alert" => promise_overdue_alert(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2])).show(),
        "promise_rebind" => promise_rebind(Case::read(&args[0]), Case::read(&args[1])).show(),
        "evidence_matches_bound" => evidence_matches_bound(Case::read(&args[0]), &<String>::read(&args[1]), &<String>::read(&args[2])).show(),
        "promise_auto_close" => promise_auto_close(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2]), Case::read(&args[3])).show(),
        _ => return None,
    })
}
