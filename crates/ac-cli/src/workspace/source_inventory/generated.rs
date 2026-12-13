// Generated from journal/spec/SourceOrigin.lean.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Origin {
    Unknown,
    Human,
    Internal,
    Conflict,
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn classify(human: bool, internal: bool) -> Origin {
    if human {
        if internal {
            Origin::Conflict
        } else {
            Origin::Human
        }
    } else if internal {
        Origin::Internal
    } else {
        Origin::Unknown
    }
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn permits_human_source(human: bool, internal: bool) -> bool {
    classify(human, internal) == Origin::Human
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Sender {
    Unknown,
    Person,
    SentByAc,
    Automated,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Standing {
    Unrecorded,
    Claimed,
    Foreign,
    Uncertain,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Claim {
    None,
    Sent,
    Doubtful,
}

/// What the delivery table records about an identity a row names.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn standing(table_read: bool, recorded: bool, same_session: bool) -> Standing {
    if !table_read {
        Standing::Uncertain
    } else if !recorded {
        Standing::Unrecorded
    } else if !same_session {
        Standing::Foreign
    } else {
        Standing::Claimed
    }
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn mention_claim(state: Standing, seen: bool) -> Claim {
    match state {
        Standing::Unrecorded => Claim::None,
        Standing::Claimed => {
            if seen {
                Claim::Doubtful
            } else {
                Claim::Sent
            }
        }
        Standing::Foreign => Claim::Doubtful,
        Standing::Uncertain => Claim::Doubtful,
    }
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn merge(x: Claim, x_1: Claim) -> Claim {
    match (x, x_1) {
        (Claim::Doubtful, _) => Claim::Doubtful,
        (_, Claim::Doubtful) => Claim::Doubtful,
        (Claim::Sent, _) => Claim::Sent,
        (_, Claim::Sent) => Claim::Sent,
        (Claim::None, Claim::None) => Claim::None,
    }
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn marked(automated: bool, meta_row: bool, summary: bool, sidechain: bool, headless: bool) -> bool {
    (((automated || meta_row) || summary) || sidechain) || headless
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn sender_of(person: bool, mark: bool, claim: Claim) -> Sender {
    match classify(person, mark || !(claim == Claim::None)) {
        Origin::Human => Sender::Person,
        Origin::Unknown => Sender::Unknown,
        Origin::Internal => {
            if mark {
                Sender::Automated
            } else if claim == Claim::Sent {
                Sender::SentByAc
            } else {
                Sender::Unknown
            }
        }
        Origin::Conflict => {
            if !mark && (claim == Claim::Sent) {
                Sender::SentByAc
            } else {
                Sender::Unknown
            }
        }
    }
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn counts(mark: bool, state: Standing) -> bool {
    !mark && (state == Standing::Claimed)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mention {
    pub delivery: String,
    pub standing: Standing,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub person: bool,
    pub marked: bool,
    pub mentions: Vec<Mention>,
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn row_claim(seen: &[String], mentions: &[Mention]) -> Claim {
    mentions.iter().fold(Claim::None, |claim, m| merge(claim, mention_claim(m.standing, seen.iter().any(|candidate| *candidate == *(&m.delivery)))))
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn row_sender(seen: &[String], row: &Row) -> Sender {
    sender_of(row.person, row.marked, row_claim(seen, &row.mentions))
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn row_counted(row: &Row) -> Vec<String> {
    (&(&row.mentions).iter().filter(|&m| counts(row.marked, m.standing)).cloned().collect::<Vec<_>>()).iter().map(|x| x.delivery.to_owned()).collect::<Vec<_>>()
}

/// What a worker may say about the commander's words at a task's creation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum OriginWords {
    Verified,
    NoneInScope,
    Unknown,
}

/// Only a linked creation scope whose recovery is verified can count the commander's messages;
/// a verified scope without one is distinct from a scope nobody can establish. An authority source
/// is no input, so it can never stand in for the request.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn origin_words(linked: bool, verified: bool, commander: u64) -> OriginWords {
    if linked && verified {
        if commander == 0 {
            OriginWords::NoneInScope
        } else {
            OriginWords::Verified
        }
    } else {
        OriginWords::Unknown
    }
}

#[cfg(test)]
#[rustfmt::skip]
impl crate::test_lean::Case for Origin {
    fn read(value: &serde_json::Value) -> Self {
        match value[0].as_str().unwrap() {
            "Unknown" => Self::Unknown,
            "Human" => Self::Human,
            "Internal" => Self::Internal,
            "Conflict" => Self::Conflict,
            other => panic!("{other}"),
        }
    }
    fn show(&self) -> serde_json::Value {
        match self {
            Self::Unknown => serde_json::json!(["Unknown"]),
            Self::Human => serde_json::json!(["Human"]),
            Self::Internal => serde_json::json!(["Internal"]),
            Self::Conflict => serde_json::json!(["Conflict"]),
        }
    }
}

#[cfg(test)]
#[rustfmt::skip]
impl crate::test_lean::Case for Sender {
    fn read(value: &serde_json::Value) -> Self {
        match value[0].as_str().unwrap() {
            "Unknown" => Self::Unknown,
            "Person" => Self::Person,
            "SentByAc" => Self::SentByAc,
            "Automated" => Self::Automated,
            other => panic!("{other}"),
        }
    }
    fn show(&self) -> serde_json::Value {
        match self {
            Self::Unknown => serde_json::json!(["Unknown"]),
            Self::Person => serde_json::json!(["Person"]),
            Self::SentByAc => serde_json::json!(["SentByAc"]),
            Self::Automated => serde_json::json!(["Automated"]),
        }
    }
}

#[cfg(test)]
#[rustfmt::skip]
impl crate::test_lean::Case for Standing {
    fn read(value: &serde_json::Value) -> Self {
        match value[0].as_str().unwrap() {
            "Unrecorded" => Self::Unrecorded,
            "Claimed" => Self::Claimed,
            "Foreign" => Self::Foreign,
            "Uncertain" => Self::Uncertain,
            other => panic!("{other}"),
        }
    }
    fn show(&self) -> serde_json::Value {
        match self {
            Self::Unrecorded => serde_json::json!(["Unrecorded"]),
            Self::Claimed => serde_json::json!(["Claimed"]),
            Self::Foreign => serde_json::json!(["Foreign"]),
            Self::Uncertain => serde_json::json!(["Uncertain"]),
        }
    }
}

#[cfg(test)]
#[rustfmt::skip]
impl crate::test_lean::Case for Claim {
    fn read(value: &serde_json::Value) -> Self {
        match value[0].as_str().unwrap() {
            "None" => Self::None,
            "Sent" => Self::Sent,
            "Doubtful" => Self::Doubtful,
            other => panic!("{other}"),
        }
    }
    fn show(&self) -> serde_json::Value {
        match self {
            Self::None => serde_json::json!(["None"]),
            Self::Sent => serde_json::json!(["Sent"]),
            Self::Doubtful => serde_json::json!(["Doubtful"]),
        }
    }
}

#[cfg(test)]
#[rustfmt::skip]
impl crate::test_lean::Case for Mention {
    fn read(value: &serde_json::Value) -> Self {
        Self { delivery: crate::test_lean::Case::read(&value[0]), standing: crate::test_lean::Case::read(&value[1]) }
    }
    fn show(&self) -> serde_json::Value {
        serde_json::json!([crate::test_lean::Case::show(&self.delivery), crate::test_lean::Case::show(&self.standing)])
    }
}

#[cfg(test)]
#[rustfmt::skip]
impl crate::test_lean::Case for Row {
    fn read(value: &serde_json::Value) -> Self {
        Self { person: crate::test_lean::Case::read(&value[0]), marked: crate::test_lean::Case::read(&value[1]), mentions: crate::test_lean::Case::read(&value[2]) }
    }
    fn show(&self) -> serde_json::Value {
        serde_json::json!([crate::test_lean::Case::show(&self.person), crate::test_lean::Case::show(&self.marked), crate::test_lean::Case::show(&self.mentions)])
    }
}

#[cfg(test)]
#[rustfmt::skip]
impl crate::test_lean::Case for OriginWords {
    fn read(value: &serde_json::Value) -> Self {
        match value[0].as_str().unwrap() {
            "Verified" => Self::Verified,
            "NoneInScope" => Self::NoneInScope,
            "Unknown" => Self::Unknown,
            other => panic!("{other}"),
        }
    }
    fn show(&self) -> serde_json::Value {
        match self {
            Self::Verified => serde_json::json!(["Verified"]),
            Self::NoneInScope => serde_json::json!(["NoneInScope"]),
            Self::Unknown => serde_json::json!(["Unknown"]),
        }
    }
}

#[cfg(test)]
#[rustfmt::skip]
pub fn rule(name: &str, args: &[serde_json::Value]) -> Option<serde_json::Value> {
    use crate::test_lean::Case;
    Some(match name {
        "classify" => classify(Case::read(&args[0]), Case::read(&args[1])).show(),
        "permits_human_source" => permits_human_source(Case::read(&args[0]), Case::read(&args[1])).show(),
        "standing" => standing(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2])).show(),
        "mention_claim" => mention_claim(Case::read(&args[0]), Case::read(&args[1])).show(),
        "merge" => merge(Case::read(&args[0]), Case::read(&args[1])).show(),
        "marked" => marked(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2]), Case::read(&args[3]), Case::read(&args[4])).show(),
        "sender_of" => sender_of(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2])).show(),
        "counts" => counts(Case::read(&args[0]), Case::read(&args[1])).show(),
        "row_claim" => row_claim(&<Vec<String>>::read(&args[0]), &<Vec<Mention>>::read(&args[1])).show(),
        "row_sender" => row_sender(&<Vec<String>>::read(&args[0]), &<Row>::read(&args[1])).show(),
        "row_counted" => row_counted(&<Row>::read(&args[0])).show(),
        "origin_words" => origin_words(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2])).show(),
        _ => return None,
    })
}
