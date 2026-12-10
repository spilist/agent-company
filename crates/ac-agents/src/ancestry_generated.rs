// Generated from conversations/spec/Contract.lean.
/// A verified main-session ancestor may contribute a user event. Compaction ends the
/// known suffix without making a claim about the preceding prefix.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AncestorStep {
    Reject,
    Boundary,
    Visit,
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn ancestor_step(same_session: bool, sidechain: bool, compact: bool) -> AncestorStep {
    if !same_session || sidechain {
        AncestorStep::Reject
    } else if compact {
        AncestorStep::Boundary
    } else {
        AncestorStep::Visit
    }
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn source_member(user: bool) -> bool {
    user
}

#[cfg(any())]
#[rustfmt::skip]
impl crate::test_lean::Case for AncestorStep {
    fn read(value: &serde_json::Value) -> Self {
        match value[0].as_str().unwrap() {
            "Reject" => Self::Reject,
            "Boundary" => Self::Boundary,
            "Visit" => Self::Visit,
            other => panic!("{other}"),
        }
    }
    fn show(&self) -> serde_json::Value {
        match self {
            Self::Reject => serde_json::json!(["Reject"]),
            Self::Boundary => serde_json::json!(["Boundary"]),
            Self::Visit => serde_json::json!(["Visit"]),
        }
    }
}

#[cfg(any())]
#[rustfmt::skip]
pub fn rule(name: &str, args: &[serde_json::Value]) -> Option<serde_json::Value> {
    use crate::test_lean::Case;
    Some(match name {
        "ancestor_step" => ancestor_step(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2])).show(),
        "source_member" => source_member(Case::read(&args[0])).show(),
        _ => return None,
    })
}
