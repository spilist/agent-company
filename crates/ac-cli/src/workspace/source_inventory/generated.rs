// Generated from journal/spec/SourceOrigin.lean.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Origin {
    Unknown,
    Human,
    Internal,
    Conflict,
}

pub fn classify(human: bool, internal: bool) -> Origin {
    match (human, internal) {
        (false, false) => Origin::Unknown,
        (false, true) => Origin::Internal,
        (true, false) => Origin::Human,
        (true, true) => Origin::Conflict,
    }
}

pub fn permits_human_source(human: bool, internal: bool) -> bool {
    match (human, internal) {
        (false, false) => false,
        (false, true) => false,
        (true, false) => true,
        (true, true) => false,
    }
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

/// What the delivery table records about an identity a row names; `phase` is the stored name.
#[rustfmt::skip]
pub fn standing(table_read: bool, recorded: bool, same_session: bool, phase: &str) -> Standing {
    let certain = matches!(phase, "submitted" | "received");
    match (table_read, recorded, same_session, certain) {
        (false, false, false, false) => Standing::Uncertain,
        (false, false, false, true) => Standing::Uncertain,
        (false, false, true, false) => Standing::Uncertain,
        (false, false, true, true) => Standing::Uncertain,
        (false, true, false, false) => Standing::Uncertain,
        (false, true, false, true) => Standing::Uncertain,
        (false, true, true, false) => Standing::Uncertain,
        (false, true, true, true) => Standing::Uncertain,
        (true, false, false, false) => Standing::Unrecorded,
        (true, false, false, true) => Standing::Unrecorded,
        (true, false, true, false) => Standing::Unrecorded,
        (true, false, true, true) => Standing::Unrecorded,
        (true, true, false, false) => Standing::Foreign,
        (true, true, false, true) => Standing::Foreign,
        (true, true, true, false) => Standing::Uncertain,
        (true, true, true, true) => Standing::Claimed,
    }
}

pub fn marked(automated: bool, meta: bool, summary: bool, sidechain: bool, headless: bool) -> bool {
    automated || meta || summary || sidechain || headless
}

#[rustfmt::skip]
pub fn mention_claim(standing: Standing, seen: bool) -> Claim {
    match (standing, seen) {
        (Standing::Unrecorded, false) => Claim::None,
        (Standing::Unrecorded, true) => Claim::None,
        (Standing::Claimed, false) => Claim::Sent,
        (Standing::Claimed, true) => Claim::Doubtful,
        (Standing::Foreign, false) => Claim::Doubtful,
        (Standing::Foreign, true) => Claim::Doubtful,
        (Standing::Uncertain, false) => Claim::Doubtful,
        (Standing::Uncertain, true) => Claim::Doubtful,
    }
}

#[rustfmt::skip]
pub fn merge(left: Claim, right: Claim) -> Claim {
    match (left, right) {
        (Claim::None, Claim::None) => Claim::None,
        (Claim::None, Claim::Sent) => Claim::Sent,
        (Claim::None, Claim::Doubtful) => Claim::Doubtful,
        (Claim::Sent, Claim::None) => Claim::Sent,
        (Claim::Sent, Claim::Sent) => Claim::Sent,
        (Claim::Sent, Claim::Doubtful) => Claim::Doubtful,
        (Claim::Doubtful, Claim::None) => Claim::Doubtful,
        (Claim::Doubtful, Claim::Sent) => Claim::Doubtful,
        (Claim::Doubtful, Claim::Doubtful) => Claim::Doubtful,
    }
}

#[rustfmt::skip]
pub fn attribute(person: bool, marked: bool, claim: Claim) -> Sender {
    match (person, marked, claim) {
        (false, false, Claim::None) => Sender::Unknown,
        (false, false, Claim::Sent) => Sender::SentByAc,
        (false, false, Claim::Doubtful) => Sender::Unknown,
        (false, true, Claim::None) => Sender::Automated,
        (false, true, Claim::Sent) => Sender::Automated,
        (false, true, Claim::Doubtful) => Sender::Automated,
        (true, false, Claim::None) => Sender::Person,
        (true, false, Claim::Sent) => Sender::SentByAc,
        (true, false, Claim::Doubtful) => Sender::Unknown,
        (true, true, Claim::None) => Sender::Unknown,
        (true, true, Claim::Sent) => Sender::Unknown,
        (true, true, Claim::Doubtful) => Sender::Unknown,
    }
}

#[rustfmt::skip]
pub fn counts(marked: bool, standing: Standing) -> bool {
    match (marked, standing) {
        (false, Standing::Unrecorded) => false,
        (false, Standing::Claimed) => true,
        (false, Standing::Foreign) => false,
        (false, Standing::Uncertain) => false,
        (true, Standing::Unrecorded) => false,
        (true, Standing::Claimed) => false,
        (true, Standing::Foreign) => false,
        (true, Standing::Uncertain) => false,
    }
}

pub struct Mention {
    pub delivery: String,
    pub standing: Standing,
}

pub struct Row {
    pub person: bool,
    pub marked: bool,
    pub mentions: Vec<Mention>,
}

/// Attributes rows in archive order; a delivery counts for the first unmarked row naming it.
#[rustfmt::skip]
pub fn attribute_all(rows: &[Row]) -> Vec<Sender> {
    let mut seen = std::collections::HashSet::new();
    rows.iter().map(|row| {
        let claim = row.mentions.iter().fold(Claim::None, |claim, mention| {
            merge(claim, mention_claim(mention.standing, seen.contains(mention.delivery.as_str())))
        });
        for mention in &row.mentions {
            if counts(row.marked, mention.standing) {
                seen.insert(mention.delivery.as_str());
            }
        }
        attribute(row.person, row.marked, claim)
    }).collect()
}
