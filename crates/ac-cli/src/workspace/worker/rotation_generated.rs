// Generated from journal/spec/Rotation.lean.
/// A machine's configured CLI and whether its account has a usable quota observation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    pub id: String,
    pub enabled: bool,
    pub available: bool,
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn enabled_for_rotation(configured: bool, skipped: bool) -> bool {
    configured && !skipped
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn recent_reading(age_ms: u64) -> bool {
    age_ms <= 1200000
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn clock_within_tolerance(ahead_ms: u64) -> bool {
    ahead_ms <= 120000
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn refresh_due(elapsed_seconds: u64) -> bool {
    300 <= elapsed_seconds
}

/// A candidate is eligible only if the operator enabled it, quota is known positive,
/// and the observed login and launcher capability match.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn eligible(enabled: bool, quota: bool, login: bool) -> bool {
    (enabled && quota) && login
}

/// One traversal keeps the first eligible candidate and the first after the cursor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Walk {
    pub passed: bool,
    pub first: Option<String>,
    pub after: Option<String>,
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn finish(result: &Walk) -> Option<String> {
    match (&result.after) {
        Some(id) => Some(id.to_owned()),
        None => result.first.to_owned(),
    }
}

/// Start immediately after the previous selection, wrapping to the first eligible candidate.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn choose(last: &Option<String>, candidates: &[Candidate]) -> Option<String> {
    finish(&candidates.iter().fold(Walk { passed: false, first: None, after: None }, |state, candidate| Walk { passed: state.passed || (*(&Some(candidate.id.to_owned())) == *last), first: if (candidate.enabled && candidate.available) && (*(&state.first) == *(&None)) {
            Some(candidate.id.to_owned())
        } else {
            state.first.to_owned()
        }, after: if ((state.passed && candidate.enabled) && candidate.available) && (*(&state.after) == *(&None)) {
            Some(candidate.id.to_owned())
        } else {
            state.after.to_owned()
        } }))
}

#[cfg(test)]
#[rustfmt::skip]
impl crate::test_lean::Case for Candidate {
    fn read(value: &serde_json::Value) -> Self {
        Self { id: crate::test_lean::Case::read(&value[0]), enabled: crate::test_lean::Case::read(&value[1]), available: crate::test_lean::Case::read(&value[2]) }
    }
    fn show(&self) -> serde_json::Value {
        serde_json::json!([crate::test_lean::Case::show(&self.id), crate::test_lean::Case::show(&self.enabled), crate::test_lean::Case::show(&self.available)])
    }
}

#[cfg(test)]
#[rustfmt::skip]
impl crate::test_lean::Case for Walk {
    fn read(value: &serde_json::Value) -> Self {
        Self { passed: crate::test_lean::Case::read(&value[0]), first: crate::test_lean::Case::read(&value[1]), after: crate::test_lean::Case::read(&value[2]) }
    }
    fn show(&self) -> serde_json::Value {
        serde_json::json!([crate::test_lean::Case::show(&self.passed), crate::test_lean::Case::show(&self.first), crate::test_lean::Case::show(&self.after)])
    }
}

#[cfg(test)]
#[rustfmt::skip]
pub fn rule(name: &str, args: &[serde_json::Value]) -> Option<serde_json::Value> {
    use crate::test_lean::Case;
    Some(match name {
        "enabled_for_rotation" => enabled_for_rotation(Case::read(&args[0]), Case::read(&args[1])).show(),
        "recent_reading" => recent_reading(Case::read(&args[0])).show(),
        "clock_within_tolerance" => clock_within_tolerance(Case::read(&args[0])).show(),
        "refresh_due" => refresh_due(Case::read(&args[0])).show(),
        "eligible" => eligible(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2])).show(),
        "finish" => finish(&<Walk>::read(&args[0])).show(),
        "choose" => choose(&<Option<String>>::read(&args[0]), &<Vec<Candidate>>::read(&args[1])).show(),
        _ => return None,
    })
}
