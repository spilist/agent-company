// Generated from company/spec/Contract.lean.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn visible(selected: &[String], source: &str, target: &str) -> bool {
    selected.iter().any(|candidate| *candidate == *source) && selected.iter().any(|candidate_1| *candidate_1 == *target)
}

#[cfg(test)]
#[rustfmt::skip]
pub fn rule(name: &str, args: &[serde_json::Value]) -> Option<serde_json::Value> {
    use crate::test_lean::Case;
    Some(match name {
        "visible" => visible(&<Vec<String>>::read(&args[0]), &<String>::read(&args[1]), &<String>::read(&args[2])).show(),
        _ => return None,
    })
}
