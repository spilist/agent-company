// Generated from conversations/spec/Contract.lean, Containers.lean and Fault.lean.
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

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub channel: String,
    pub kind: String,
    pub seen: u64,
    pub succeeded: bool,
    pub pending: Option<u64>,
    pub detail: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Due {
    pub detail: String,
    pub since: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FaultResult {
    pub lines: Vec<Line>,
    pub due: Vec<Due>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reminder {
    pub identity: String,
    pub since: Option<u64>,
}

/// The one rule by which a hook forgets a told fault, whatever its kind:
/// it was seen to succeed and was last seen ten minutes or more ago.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn fault_forgotten(succeeded: bool, age: u64) -> bool {
    succeeded && (600 <= age)
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn fault_line_seen(was: u64, now: u64) -> u64 {
    if was < now {
        was
    } else {
        now
    }
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn fault_lines_after(known: &[Line], kind: &str, current: &[String], absent_succeeded: bool, now: u64) -> Vec<Line> {
    known.iter().flat_map(|line| (if !(*(&line.kind) == *kind) {
        vec![line.to_owned()]
    } else if fault_forgotten(line.succeeded || (!current.iter().any(|candidate_2| *candidate_2 == *(&line.detail)) && (absent_succeeded || current.is_empty())), now.saturating_sub(fault_line_seen(line.seen, now))) {
        vec![]
    } else if current.iter().any(|candidate_1| *candidate_1 == *(&line.detail)) {
        vec![Line { channel: line.channel.to_owned(), kind: line.kind.to_owned(), seen: now, succeeded: false, pending: line.pending, detail: line.detail.to_owned() }]
    } else {
        vec![Line { channel: line.channel.to_owned(), kind: line.kind.to_owned(), seen: fault_line_seen(line.seen, now), succeeded: line.succeeded || (!current.iter().any(|candidate| *candidate == *(&line.detail)) && (absent_succeeded || current.is_empty())), pending: line.pending, detail: line.detail.to_owned() }]
    })).collect::<Vec<_>>()
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn fault_observed(known: &[Line], channel: &str, kind: &str, details: &[String], tell: bool, now: u64) -> FaultResult {
    details.iter().fold(FaultResult { lines: known.to_owned(), due: vec![] }, |state, detail| (if !tell {
        state
    } else {
        match (&(&state.lines).iter().find(|&line| (((*(&line.channel) == *channel) && (*(&line.kind) == *kind)) && (*(&line.detail) == *detail))).cloned()) {
            Some(line_1) => {
                match line_1.pending {
                    Some(since) => FaultResult { lines: state.lines.to_owned(), due: [state.due.to_owned(), vec![Due { detail: detail.to_owned(), since }]].concat() },
                    None => state,
                }
            }
            None => FaultResult { lines: [state.lines.to_owned(), vec![Line { channel: channel.to_owned(), kind: kind.to_owned(), seen: now, succeeded: false, pending: Some(now), detail: detail.to_owned() }]].concat(), due: [state.due.to_owned(), vec![Due { detail: detail.to_owned(), since: now }]].concat() },
        }
    }))
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn fault_acknowledged(known: &[Line], channel: &str, kind: &str, detail: &str, since: u64) -> Vec<Line> {
    known.iter().map(|line| (if ((*(&line.channel) == *channel) && (*(&line.kind) == *kind)) && (*(&line.detail) == *detail) {
        match line.pending {
            Some(since_1) => {
                if since_1 == since {
                    Line { channel: line.channel.to_owned(), kind: line.kind.to_owned(), seen: line.seen, succeeded: line.succeeded, pending: None, detail: line.detail.to_owned() }
                } else {
                    line.to_owned()
                }
            }
            None => line.to_owned(),
        }
    } else {
        line.to_owned()
    })).collect::<Vec<_>>()
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn reminder_observed(held: &Reminder, identity: &str, owed: bool, fresh: u64) -> Reminder {
    if !owed {
        Reminder { identity: identity.to_owned(), since: None }
    } else if *(&held.identity) == *identity {
        held.to_owned()
    } else {
        Reminder { identity: identity.to_owned(), since: Some(fresh) }
    }
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn reminder_acknowledged(held: &Reminder, identity: &str, since: u64) -> Reminder {
    match held.since {
        Some(since_1) => {
            if (*(&held.identity) == *identity) && (since_1 == since) {
                Reminder { identity: held.identity.to_owned(), since: None }
            } else {
                held.to_owned()
            }
        }
        None => held.to_owned(),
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
impl crate::test_lean::Case for Line {
    fn read(value: &serde_json::Value) -> Self {
        Self { channel: crate::test_lean::Case::read(&value[0]), kind: crate::test_lean::Case::read(&value[1]), seen: crate::test_lean::Case::read(&value[2]), succeeded: crate::test_lean::Case::read(&value[3]), pending: crate::test_lean::Case::read(&value[4]), detail: crate::test_lean::Case::read(&value[5]) }
    }
    fn show(&self) -> serde_json::Value {
        serde_json::json!([crate::test_lean::Case::show(&self.channel), crate::test_lean::Case::show(&self.kind), crate::test_lean::Case::show(&self.seen), crate::test_lean::Case::show(&self.succeeded), crate::test_lean::Case::show(&self.pending), crate::test_lean::Case::show(&self.detail)])
    }
}

#[cfg(test)]
#[rustfmt::skip]
impl crate::test_lean::Case for Due {
    fn read(value: &serde_json::Value) -> Self {
        Self { detail: crate::test_lean::Case::read(&value[0]), since: crate::test_lean::Case::read(&value[1]) }
    }
    fn show(&self) -> serde_json::Value {
        serde_json::json!([crate::test_lean::Case::show(&self.detail), crate::test_lean::Case::show(&self.since)])
    }
}

#[cfg(test)]
#[rustfmt::skip]
impl crate::test_lean::Case for FaultResult {
    fn read(value: &serde_json::Value) -> Self {
        Self { lines: crate::test_lean::Case::read(&value[0]), due: crate::test_lean::Case::read(&value[1]) }
    }
    fn show(&self) -> serde_json::Value {
        serde_json::json!([crate::test_lean::Case::show(&self.lines), crate::test_lean::Case::show(&self.due)])
    }
}

#[cfg(test)]
#[rustfmt::skip]
impl crate::test_lean::Case for Reminder {
    fn read(value: &serde_json::Value) -> Self {
        Self { identity: crate::test_lean::Case::read(&value[0]), since: crate::test_lean::Case::read(&value[1]) }
    }
    fn show(&self) -> serde_json::Value {
        serde_json::json!([crate::test_lean::Case::show(&self.identity), crate::test_lean::Case::show(&self.since)])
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
        "fault_forgotten" => fault_forgotten(Case::read(&args[0]), Case::read(&args[1])).show(),
        "fault_line_seen" => fault_line_seen(Case::read(&args[0]), Case::read(&args[1])).show(),
        "fault_lines_after" => fault_lines_after(&<Vec<Line>>::read(&args[0]), &<String>::read(&args[1]), &<Vec<String>>::read(&args[2]), Case::read(&args[3]), Case::read(&args[4])).show(),
        "fault_observed" => fault_observed(&<Vec<Line>>::read(&args[0]), &<String>::read(&args[1]), &<String>::read(&args[2]), &<Vec<String>>::read(&args[3]), Case::read(&args[4]), Case::read(&args[5])).show(),
        "fault_acknowledged" => fault_acknowledged(&<Vec<Line>>::read(&args[0]), &<String>::read(&args[1]), &<String>::read(&args[2]), &<String>::read(&args[3]), Case::read(&args[4])).show(),
        "reminder_observed" => reminder_observed(&<Reminder>::read(&args[0]), &<String>::read(&args[1]), Case::read(&args[2]), Case::read(&args[3])).show(),
        "reminder_acknowledged" => reminder_acknowledged(&<Reminder>::read(&args[0]), &<String>::read(&args[1]), Case::read(&args[2])).show(),
        _ => return None,
    })
}
