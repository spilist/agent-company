// Generated from conversations/spec/Contract.lean and Containers.lean.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn launch_hook(pending: bool, matched: bool, verified: bool, fresh: bool, compatible: bool) -> bool {
    ((!pending || matched) && verified) && (fresh || compatible)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Disposition {
    Insert,
    Replay,
    Conflict,
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn classify(present: bool, identical: bool) -> Disposition {
    if present {
        if identical {
            Disposition::Replay
        } else {
            Disposition::Conflict
        }
    } else {
        Disposition::Insert
    }
}

/// What storing a snapshot does, given how its bytes relate to the container of its source.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StoreAction {
    Known,
    Refer,
    Extend,
    ByLength,
    Open,
    Apart,
    Damaged,
}

/// What the container file holds past the length this database recorded, compared with the
/// incoming bytes there: a shorter file, nothing, the same bytes, or other bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Past {
    Missing,
    Nothing,
    Agreeing,
    Differing,
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn past_of(available: u64, stored: u64, tail_agrees: bool) -> Past {
    if available < stored {
        Past::Missing
    } else if available == stored {
        Past::Nothing
    } else if tail_agrees {
        Past::Agreeing
    } else {
        Past::Differing
    }
}

/// `recorded`: the digest already has a record. `present`: the source has a container.
/// `agrees`: the shorter of the recorded bytes and the incoming bytes is a prefix of the longer,
/// and the caller lets the snapshot join that container.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn store_action(recorded: bool, present: bool, stored: u64, incoming: u64, agrees: bool, past: Past) -> StoreAction {
    if recorded {
        StoreAction::Known
    } else if !present {
        StoreAction::Open
    } else if past == Past::Missing {
        StoreAction::Damaged
    } else if !agrees {
        StoreAction::Apart
    } else if stored < incoming {
        if past == Past::Differing {
            StoreAction::Apart
        } else {
            StoreAction::Extend
        }
    } else if stored == incoming {
        StoreAction::Refer
    } else {
        StoreAction::ByLength
    }
}

#[cfg(test)]
#[rustfmt::skip]
impl crate::test_lean::Case for Disposition {
    fn read(value: &serde_json::Value) -> Self {
        match value[0].as_str().unwrap() {
            "Insert" => Self::Insert,
            "Replay" => Self::Replay,
            "Conflict" => Self::Conflict,
            other => panic!("{other}"),
        }
    }
    fn show(&self) -> serde_json::Value {
        match self {
            Self::Insert => serde_json::json!(["Insert"]),
            Self::Replay => serde_json::json!(["Replay"]),
            Self::Conflict => serde_json::json!(["Conflict"]),
        }
    }
}

#[cfg(test)]
#[rustfmt::skip]
impl crate::test_lean::Case for StoreAction {
    fn read(value: &serde_json::Value) -> Self {
        match value[0].as_str().unwrap() {
            "Known" => Self::Known,
            "Refer" => Self::Refer,
            "Extend" => Self::Extend,
            "ByLength" => Self::ByLength,
            "Open" => Self::Open,
            "Apart" => Self::Apart,
            "Damaged" => Self::Damaged,
            other => panic!("{other}"),
        }
    }
    fn show(&self) -> serde_json::Value {
        match self {
            Self::Known => serde_json::json!(["Known"]),
            Self::Refer => serde_json::json!(["Refer"]),
            Self::Extend => serde_json::json!(["Extend"]),
            Self::ByLength => serde_json::json!(["ByLength"]),
            Self::Open => serde_json::json!(["Open"]),
            Self::Apart => serde_json::json!(["Apart"]),
            Self::Damaged => serde_json::json!(["Damaged"]),
        }
    }
}

#[cfg(test)]
#[rustfmt::skip]
impl crate::test_lean::Case for Past {
    fn read(value: &serde_json::Value) -> Self {
        match value[0].as_str().unwrap() {
            "Missing" => Self::Missing,
            "Nothing" => Self::Nothing,
            "Agreeing" => Self::Agreeing,
            "Differing" => Self::Differing,
            other => panic!("{other}"),
        }
    }
    fn show(&self) -> serde_json::Value {
        match self {
            Self::Missing => serde_json::json!(["Missing"]),
            Self::Nothing => serde_json::json!(["Nothing"]),
            Self::Agreeing => serde_json::json!(["Agreeing"]),
            Self::Differing => serde_json::json!(["Differing"]),
        }
    }
}

#[cfg(test)]
#[rustfmt::skip]
pub fn rule(name: &str, args: &[serde_json::Value]) -> Option<serde_json::Value> {
    use crate::test_lean::Case;
    Some(match name {
        "launch_hook" => launch_hook(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2]), Case::read(&args[3]), Case::read(&args[4])).show(),
        "classify" => classify(Case::read(&args[0]), Case::read(&args[1])).show(),
        "past_of" => past_of(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2])).show(),
        "store_action" => store_action(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2]), Case::read(&args[3]), Case::read(&args[4]), Case::read(&args[5])).show(),
        _ => return None,
    })
}
